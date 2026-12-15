<?php

// Runs every synthetic case in ../cases/*.json through digitick/sepa-xml 3.2.0,
// normalises creation timestamps and XML whitespace deterministically, validates
// every XML output against the official ISO 20022 XSD, and writes ../fixtures/<group>.json.

declare(strict_types=1);

date_default_timezone_set('UTC');

require __DIR__ . '/vendor/autoload.php';

use Digitick\Sepa\DomBuilder\CustomerCreditTransferDomBuilder;
use Digitick\Sepa\DomBuilder\CustomerDirectDebitTransferDomBuilder;
use Digitick\Sepa\DomBuilder\DomBuilderFactory;
use Digitick\Sepa\GroupHeader;
use Digitick\Sepa\PaymentInformation;
use Digitick\Sepa\TransferFile\CustomerCreditTransferFile;
use Digitick\Sepa\TransferFile\CustomerDirectDebitTransferFile;
use Digitick\Sepa\TransferFile\Factory\TransferFileFacadeFactory;
use Digitick\Sepa\TransferInformation\CustomerCreditTransferInformation;
use Digitick\Sepa\TransferInformation\CustomerDirectDebitTransferInformation;
use Digitick\Sepa\Util\MessageFormat;
use Digitick\Sepa\Util\Sanitizer;

$casesDir = dirname(__DIR__) . '/cases';
$outDir = dirname(__DIR__) . '/fixtures';
@mkdir($outDir, 0o755, true);

$installed = json_decode((string) file_get_contents(__DIR__ . '/vendor/composer/installed.json'), true, flags: JSON_THROW_ON_ERROR);
$versions = [];
foreach ($installed['packages'] ?? $installed as $package) {
    $versions[$package['name']] = $package['version'];
}
ksort($versions);

$caseFiles = glob($casesDir . '/*.json') ?: [];
sort($caseFiles);

foreach ($caseFiles as $file) {
    $group = basename($file, '.json');
    $cases = json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR);
    $out = [];
    foreach ($cases['cases'] as $case) {
        Sanitizer::resetSanitizer();
        $out[] = ['id' => $case['id'], 'out' => dispatch($case)];
        Sanitizer::resetSanitizer();
    }
    $fixture = [
        'generated_by' => [
            'generator' => 'conformance/php/generate.php',
            'php' => PHP_VERSION,
            'packages' => $versions,
        ],
        'group' => $group,
        'cases' => $out,
    ];
    file_put_contents(
        "$outDir/$group.json",
        json_encode($fixture, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE) . "\n"
    );
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function dispatch(array $case): array
{
    $expectError = (bool) ($case['expect_error'] ?? false);

    try {
        $result = match ($case['fn']) {
            'credit_transfer' => runCreditTransfer($case),
            'credit_transfer_facade' => runCreditTransferFacade($case),
            'credit_transfer_facade_failed_render_retry' => runCreditTransferFacadeFailedRenderRetry($case),
            'direct_debit' => runDirectDebit($case),
            'direct_debit_facade' => runDirectDebitFacade($case),
            'message_format_parse' => runMessageFormatParse($case),
            'message_format_list' => runMessageFormatList(),
            'amount_format' => runAmountFormat($case),
            'sanitize' => runSanitize($case),
            'sanitize_modes' => runSanitizeModes($case),
            'group_header_test_flag' => runGroupHeaderTestFlag($case),
            'error_scenario' => runErrorScenario($case),
            default => throw new InvalidArgumentException("Unknown fn: {$case['fn']}"),
        };
    } catch (Throwable $e) {
        if (!$expectError) {
            throw $e;
        }

        return [
            'ok' => false,
            'error_class' => get_class($e),
            'error_message' => $e->getMessage(),
        ];
    }

    if ($expectError) {
        throw new RuntimeException("Case {$case['id']} expected an error but succeeded.");
    }

    return $result;
}

/**
 * @param array<string, mixed> $cfg
 */
function buildGroupHeader(array $cfg): GroupHeader
{
    $gh = new GroupHeader(
        $cfg['message_id'],
        $cfg['initiating_party_name'],
        (bool) ($cfg['is_test'] ?? false)
    );
    if (isset($cfg['initiating_party_id'])) {
        $gh->setInitiatingPartyId($cfg['initiating_party_id']);
    }
    if (isset($cfg['initiating_party_scheme'])) {
        $gh->setInitiatingPartyIdentificationScheme($cfg['initiating_party_scheme']);
    }
    if (isset($cfg['issuer'])) {
        $gh->setIssuer($cfg['issuer']);
    }
    if (isset($cfg['creation_date_time_format'])) {
        $gh->setCreationDateTimeFormat($cfg['creation_date_time_format']);
    }

    return $gh;
}

/**
 * Freeze <CreDtTm> (and optional relative default due date) to deterministic values,
 * normalise XML whitespace, and assert XSD validity against the official ISO 20022 XSD.
 *
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function finalizeXmlOutput(string $rawXml, string $painFormat, array $case): array
{
    $frozenCreDtTm = (string) ($case['frozen_creation_date_time'] ?? '2026-06-15T10:30:00+00:00');
    $expectedFormatRegex = $case['expected_cre_dt_tm_regex'] ?? null;
    $expectXsdValid = (bool) ($case['expect_xsd_valid'] ?? true);

    $dom = new DOMDocument('1.0', 'UTF-8');
    $dom->preserveWhiteSpace = false;
    $dom->formatOutput = true;
    if (!$dom->loadXML($rawXml)) {
        throw new RuntimeException("Case {$case['id']}: generated XML failed to parse.");
    }

    $xpath = new DOMXPath($dom);
    $xpath->registerNamespace('ns', 'urn:iso:std:iso:20022:tech:xsd:' . $painFormat);
    $nodes = $xpath->query('//ns:GrpHdr/ns:CreDtTm');
    if ($nodes === false || $nodes->length !== 1) {
        throw new RuntimeException("Case {$case['id']}: expected exactly one <CreDtTm> node.");
    }
    $creDtTmNode = $nodes->item(0);
    if ($expectedFormatRegex !== null && !preg_match($expectedFormatRegex, $creDtTmNode->textContent)) {
        throw new RuntimeException(sprintf(
            'Case %s: generated CreDtTm "%s" did not match expected format regex "%s".',
            $case['id'],
            $creDtTmNode->textContent,
            $expectedFormatRegex
        ));
    }
    $creDtTmNode->textContent = $frozenCreDtTm;

    $extra = [];
    if (isset($case['verify_default_due_date_offset_days'])) {
        $offsetDays = (int) $case['verify_default_due_date_offset_days'];
        $expectedDate = (new DateTimeImmutable('today'))->modify(sprintf('%+d day', $offsetDays))->format('Y-m-d');
        $frozenDueDate = (string) ($case['frozen_due_date'] ?? '2026-06-20');
        $dateNodes = $xpath->query('//ns:PmtInf/ns:ReqdExctnDt/ns:Dt | //ns:PmtInf/ns:ReqdExctnDt[not(ns:Dt)] | //ns:PmtInf/ns:ReqdColltnDt');
        if ($dateNodes === false || $dateNodes->length === 0) {
            throw new RuntimeException("Case {$case['id']}: expected due date node.");
        }
        foreach ($dateNodes as $dn) {
            if ($dn->textContent !== $expectedDate) {
                throw new RuntimeException(sprintf(
                    'Case %s: expected default due date %s (offset %+d days), got %s.',
                    $case['id'],
                    $expectedDate,
                    $offsetDays,
                    $dn->textContent
                ));
            }
            $dn->textContent = $frozenDueDate;
        }
        $extra['default_due_date_offset_days'] = $offsetDays;
    }

    $xml = (string) $dom->saveXML();
    $xml = str_replace("\r\n", "\n", $xml);

    $schemaPath = (new MessageFormat($painFormat))->getBundledSchemaPath();
    if ($schemaPath === null) {
        throw new RuntimeException("No official XSD found for {$painFormat}");
    }

    $xsdErrors = validateXmlAgainstXsd($xml, $schemaPath);
    $xsdValid = $xsdErrors === [];
    if ($xsdValid !== $expectXsdValid) {
        throw new RuntimeException(sprintf(
            'Case %s: expected xsd_valid=%s but got %s (errors: %s)',
            $case['id'],
            $expectXsdValid ? 'true' : 'false',
            $xsdValid ? 'true' : 'false',
            json_encode($xsdErrors)
        ));
    }

    return array_merge([
        'ok' => true,
        'pain_format' => $painFormat,
        'xml' => $xml,
        'xsd_valid' => $xsdValid,
        'xsd_errors' => $xsdErrors,
    ], $extra);
}

/**
 * @return list<string>
 */
function validateXmlAgainstXsd(string $xml, string $xsdPath): array
{
    $doc = new DOMDocument('1.0', 'UTF-8');
    $prev = libxml_use_internal_errors(true);
    libxml_clear_errors();
    $errors = [];
    try {
        $doc->loadXML($xml);
        $doc->schemaValidate($xsdPath);
        foreach (libxml_get_errors() as $err) {
            $errors[] = sprintf('Line %d: %s', $err->line, trim($err->message));
        }
    } finally {
        libxml_clear_errors();
        libxml_use_internal_errors($prev);
    }

    return $errors;
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runCreditTransfer(array $case): array
{
    if (!empty($case['disable_sanitizer'])) {
        Sanitizer::disableSanitizer();
    }

    $painFormat = $case['pain_format'] ?? 'pain.001.001.09';
    $withSchemaLocation = (bool) ($case['with_schema_location'] ?? true);
    $gh = buildGroupHeader($case['group_header']);
    $file = new CustomerCreditTransferFile($gh);

    foreach ($case['payments'] as $pmt) {
        $pi = new PaymentInformation(
            $pmt['id'],
            $pmt['origin_iban'],
            $pmt['origin_bic'] ?? null,
            $pmt['origin_name'],
            $pmt['origin_currency'] ?? 'EUR'
        );
        if (isset($pmt['due_date'])) {
            $pi->setDueDate(new DateTimeImmutable($pmt['due_date']));
        }
        if (isset($pmt['due_date_format'])) {
            $pi->setDueDateFormat($pmt['due_date_format']);
        }
        if (array_key_exists('batch_booking', $pmt) && $pmt['batch_booking'] !== null) {
            $pi->setBatchBooking((bool) $pmt['batch_booking']);
        }
        if (isset($pmt['instruction_priority'])) {
            $pi->setInstructionPriority($pmt['instruction_priority']);
        }
        if (isset($pmt['local_instrument_code'])) {
            $pi->setLocalInstrumentCode($pmt['local_instrument_code']);
        }
        if (isset($pmt['local_instrument_proprietary'])) {
            $pi->setLocalInstrumentProprietary($pmt['local_instrument_proprietary']);
        }
        if (isset($pmt['category_purpose_code'])) {
            $pi->setCategoryPurposeCode($pmt['category_purpose_code']);
        }
        if (isset($pmt['origin_party_id'])) {
            $pi->setOriginBankPartyIdentification($pmt['origin_party_id']);
        }
        if (isset($pmt['origin_party_scheme'])) {
            $pi->setOriginBankPartyIdentificationScheme($pmt['origin_party_scheme']);
        }

        foreach ($pmt['transfers'] as $tx) {
            $t = new CustomerCreditTransferInformation(
                (int) $tx['amount'],
                $tx['iban'],
                $tx['name'],
                $tx['end_to_end_id'] ?? null
            );
            if (array_key_exists('bic', $tx) && $tx['bic'] !== null) {
                $t->setBic((string) $tx['bic']);
            }
            if (isset($tx['currency'])) {
                $t->setCurrency($tx['currency']);
            }
            if (isset($tx['instruction_id'])) {
                $t->setInstructionId($tx['instruction_id']);
            }
            if (isset($tx['uetr'])) {
                $t->setUUID($tx['uetr']);
            }
            if (isset($tx['service_level_code'])) {
                $t->setServiceLevelCode($tx['service_level_code']);
            }
            if (isset($tx['local_instrument_code'])) {
                $t->setLocalInstrumentCode($tx['local_instrument_code']);
            }
            if (isset($tx['local_instrument_proprietary'])) {
                $t->setLocalInstrumentProprietary($tx['local_instrument_proprietary']);
            }
            if (isset($tx['category_purpose_code'])) {
                $t->setCategoryPurposeCode($tx['category_purpose_code']);
            }
            if (isset($tx['purpose_code'])) {
                $t->setPurposeCode($tx['purpose_code']);
            }
            if (isset($tx['creditor_reference'])) {
                $t->setCreditorReference($tx['creditor_reference']);
            }
            if (isset($tx['creditor_reference_type'])) {
                $t->setCreditorReferenceType($tx['creditor_reference_type']);
            }
            if (isset($tx['remittance_information'])) {
                $t->setRemittanceInformation($tx['remittance_information']);
            }
            if (isset($tx['street_name'])) {
                $t->setStreetName($tx['street_name']);
            }
            if (isset($tx['building_number'])) {
                $t->setBuildingNumber($tx['building_number']);
            }
            if (isset($tx['floor_number'])) {
                $t->setFloorNumber($tx['floor_number']);
            }
            if (isset($tx['post_code'])) {
                $t->setPostCode($tx['post_code']);
            }
            if (isset($tx['town_name'])) {
                $t->setTownName($tx['town_name']);
            }
            if (isset($tx['country'])) {
                $t->setCountry($tx['country']);
            }
            if (isset($tx['postal_address'])) {
                $t->setPostalAddress($tx['postal_address']);
            }
            $pi->addTransfer($t);
        }

        $file->addPaymentInformation($pi);
    }

    $builder = new CustomerCreditTransferDomBuilder($painFormat, $withSchemaLocation);
    if (!empty($case['omit_group_header_control_sum'])) {
        $builder->setOmitGroupHeaderControlSum(true);
    }
    if (!empty($case['omit_agent_if_bic_missing'])) {
        $builder->setOmitAgentElementIfBicMissing(true);
    }
    $file->accept($builder);

    return finalizeXmlOutput($builder->asXml(), $painFormat, $case);
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runCreditTransferFacade(array $case): array
{
    $painFormat = $case['pain_format'] ?? 'pain.001.001.09';
    $facade = TransferFileFacadeFactory::createCustomerCredit(
        $case['group_header']['message_id'],
        $case['group_header']['initiating_party_name'],
        $painFormat
    );
    if (!empty($case['omit_group_header_control_sum'])) {
        $facade->setOmitGroupHeaderControlSum(true);
    }
    if (!empty($case['omit_agent_if_bic_missing'])) {
        $facade->setOmitAgentElementIfBicMissing(true);
    }

    foreach ($case['payments'] as $pmtName => $pmt) {
        $facade->addPaymentInfo($pmtName, $pmt['info']);
        foreach ($pmt['transfers'] as $tx) {
            $facade->addTransfer($pmtName, $tx);
        }
    }

    $xml1 = $facade->asXML();
    $xml2 = $facade->asXML();
    if ($xml1 !== $xml2) {
        throw new RuntimeException('Facade asXML() was not idempotent.');
    }

    return finalizeXmlOutput($xml1, $painFormat, $case);
}

/**
 * Demonstrates PHP's failed-render retry bug: calling asXML() on an empty SCT payment block
 * throws InvalidTransferFileConfiguration after already flushing the payment into the transfer file;
 * adding a transaction and retrying asXML() then duplicates <PmtInf>.
 *
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runCreditTransferFacadeFailedRenderRetry(array $case): array
{
    $painFormat = $case['pain_format'] ?? 'pain.001.001.09';
    $facade = TransferFileFacadeFactory::createCustomerCredit(
        $case['group_header']['message_id'],
        $case['group_header']['initiating_party_name'],
        $painFormat
    );
    $facade->addPaymentInfo('batch1', $case['payment_info']);

    $firstError = null;
    try {
        $facade->asXML();
    } catch (Throwable $e) {
        $firstError = get_class($e) . ': ' . $e->getMessage();
    }
    if ($firstError === null) {
        throw new RuntimeException('Expected initial render on empty batch to fail.');
    }

    $facade->addTransfer('batch1', $case['transfer']);
    $out = finalizeXmlOutput($facade->asXML(), $painFormat, $case);
    $out['first_render_error'] = $firstError;

    return $out;
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runDirectDebit(array $case): array
{
    $painFormat = $case['pain_format'] ?? 'pain.008.001.09';
    $withSchemaLocation = (bool) ($case['with_schema_location'] ?? true);
    $gh = buildGroupHeader($case['group_header']);
    $file = new CustomerDirectDebitTransferFile($gh);

    foreach ($case['payments'] as $pmt) {
        $pi = new PaymentInformation(
            $pmt['id'],
            $pmt['origin_iban'],
            $pmt['origin_bic'] ?? null,
            $pmt['origin_name'],
            $pmt['origin_currency'] ?? 'EUR'
        );
        if (isset($pmt['sequence_type'])) {
            $pi->setSequenceType($pmt['sequence_type']);
        }
        if (isset($pmt['creditor_id'])) {
            $pi->setCreditorId($pmt['creditor_id']);
        }
        if (isset($pmt['local_instrument_code'])) {
            $pi->setLocalInstrumentCode($pmt['local_instrument_code']);
        }
        if (isset($pmt['due_date'])) {
            $pi->setDueDate(new DateTimeImmutable($pmt['due_date']));
        }
        if (array_key_exists('batch_booking', $pmt) && $pmt['batch_booking'] !== null) {
            $pi->setBatchBooking((bool) $pmt['batch_booking']);
        }
        if (isset($pmt['instruction_priority'])) {
            $pi->setInstructionPriority($pmt['instruction_priority']);
        }
        if (isset($pmt['origin_street_name'])) {
            $pi->setOriginStreetName($pmt['origin_street_name']);
        }
        if (isset($pmt['origin_building_number'])) {
            $pi->setOriginBuildingNumber($pmt['origin_building_number']);
        }
        if (isset($pmt['origin_post_code'])) {
            $pi->setOriginPostCode($pmt['origin_post_code']);
        }
        if (isset($pmt['origin_town_name'])) {
            $pi->setOriginTownName($pmt['origin_town_name']);
        }
        if (isset($pmt['origin_country'])) {
            $pi->setOriginCountry($pmt['origin_country']);
        }

        foreach ($pmt['transfers'] as $tx) {
            $t = new CustomerDirectDebitTransferInformation(
                (int) $tx['amount'],
                $tx['iban'],
                $tx['name'],
                $tx['end_to_end_id'] ?? null
            );
            if (array_key_exists('bic', $tx) && $tx['bic'] !== null) {
                $t->setBic((string) $tx['bic']);
            }
            if (isset($tx['currency'])) {
                $t->setCurrency($tx['currency']);
            }
            if (isset($tx['instruction_id'])) {
                $t->setInstructionId($tx['instruction_id']);
            }
            if (isset($tx['uetr'])) {
                $t->setUUID($tx['uetr']);
            }
            if (isset($tx['mandate_id'])) {
                $t->setMandateId($tx['mandate_id']);
            }
            if (isset($tx['mandate_sign_date'])) {
                $t->setMandateSignDate(new DateTimeImmutable($tx['mandate_sign_date']));
            }
            if (isset($tx['creditor_reference'])) {
                $t->setCreditorReference($tx['creditor_reference']);
            }
            if (isset($tx['creditor_reference_type'])) {
                $t->setCreditorReferenceType($tx['creditor_reference_type']);
            }
            if (isset($tx['remittance_information'])) {
                $t->setRemittanceInformation($tx['remittance_information']);
            }
            if (isset($tx['street_name'])) {
                $t->setStreetName($tx['street_name']);
            }
            if (isset($tx['building_number'])) {
                $t->setBuildingNumber($tx['building_number']);
            }
            if (isset($tx['floor_number'])) {
                $t->setFloorNumber($tx['floor_number']);
            }
            if (isset($tx['post_code'])) {
                $t->setPostCode($tx['post_code']);
            }
            if (isset($tx['town_name'])) {
                $t->setTownName($tx['town_name']);
            }
            if (isset($tx['country'])) {
                $t->setCountry($tx['country']);
            }
            if (isset($tx['postal_address'])) {
                $t->setPostalAddress($tx['postal_address']);
            }
            if (isset($tx['ultimate_debtor_name'])) {
                $t->setUltimateDebtorName($tx['ultimate_debtor_name']);
            }
            if (!empty($tx['amended_debtor_account'])) {
                $t->setAmendedDebtorAccount(true);
            }
            if (isset($tx['original_debtor_iban'])) {
                $t->setOriginalDebtorIban($tx['original_debtor_iban']);
            }
            if (isset($tx['original_mandate_id'])) {
                $t->setOriginalMandateId($tx['original_mandate_id']);
            }
            $pi->addTransfer($t);
        }

        $file->addPaymentInformation($pi);
    }

    $builder = new CustomerDirectDebitTransferDomBuilder($painFormat, $withSchemaLocation);
    if (!empty($case['omit_group_header_control_sum'])) {
        $builder->setOmitGroupHeaderControlSum(true);
    }
    if (!empty($case['omit_agent_if_bic_missing'])) {
        $builder->setOmitAgentElementIfBicMissing(true);
    }
    $file->accept($builder);

    return finalizeXmlOutput($builder->asXml(), $painFormat, $case);
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runDirectDebitFacade(array $case): array
{
    $painFormat = $case['pain_format'] ?? 'pain.008.001.09';
    $facade = TransferFileFacadeFactory::createDirectDebit(
        $case['group_header']['message_id'],
        $case['group_header']['initiating_party_name'],
        $painFormat
    );
    if (!empty($case['omit_group_header_control_sum'])) {
        $facade->setOmitGroupHeaderControlSum(true);
    }
    if (!empty($case['omit_agent_if_bic_missing'])) {
        $facade->setOmitAgentElementIfBicMissing(true);
    }

    foreach ($case['payments'] as $pmtName => $pmt) {
        $facade->addPaymentInfo($pmtName, $pmt['info']);
        foreach ($pmt['transfers'] as $tx) {
            $facade->addTransfer($pmtName, $tx);
        }
    }

    $xml1 = $facade->asXML();
    $xml2 = $facade->asXML();
    if ($xml1 !== $xml2) {
        throw new RuntimeException('Facade asXML() was not idempotent.');
    }

    return finalizeXmlOutput($xml1, $painFormat, $case);
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runMessageFormatParse(array $case): array
{
    $mf = new MessageFormat($case['input']);

    return [
        'ok' => true,
        'result' => [
            'message_name' => $mf->getMessageName(),
            'type' => $mf->getType(),
            'sub_type' => $mf->getSubType(),
            'variant' => $mf->getVariant(),
            'version' => $mf->getVersion(),
            'is_credit_transfer' => $mf->isCreditTransfer(),
            'is_direct_debit' => $mf->isDirectDebit(),
            'is_supported' => $mf->isSupported(),
            'has_bundled_schema' => $mf->getBundledSchemaPath() !== null,
        ],
    ];
}

/**
 * @return array<string, mixed>
 */
function runMessageFormatList(): array
{
    $mf = new MessageFormat('pain.001.001.09');

    return [
        'ok' => true,
        'result' => [
            'supported' => $mf->getSupportedMessageFormats(),
            'defaults' => MessageFormat::$defaultMessageFormats,
        ],
    ];
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runAmountFormat(array $case): array
{
    $formatter = new class('pain.001.001.09') extends CustomerCreditTransferDomBuilder {
        public function formatCents(int $cents): string
        {
            return $this->intToCurrency($cents);
        }
    };

    $formatted = [];
    foreach ($case['amounts'] as $cents) {
        $formatted[(string) $cents] = $formatter->formatCents((int) $cents);
    }

    return [
        'ok' => true,
        'result' => $formatted,
    ];
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runSanitize(array $case): array
{
    return [
        'ok' => true,
        'result' => Sanitizer::sanitize($case['input']),
    ];
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runSanitizeModes(array $case): array
{
    $input = $case['input'];
    $defaultOut = Sanitizer::sanitize($input);

    Sanitizer::setSanitizer(static fn (string $v): string => strtoupper($v));
    $customOut = Sanitizer::sanitize($input);

    Sanitizer::disableSanitizer();
    $disabledOut = Sanitizer::sanitize($input);

    Sanitizer::resetSanitizer();
    $resetOut = Sanitizer::sanitize($input);

    return [
        'ok' => true,
        'result' => [
            'default' => $defaultOut,
            'custom' => $customOut,
            'disabled' => $disabledOut,
            'reset' => $resetOut,
        ],
    ];
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runGroupHeaderTestFlag(array $case): array
{
    $ghDefault = new GroupHeader($case['message_id'], $case['name']);
    $ghTrue = new GroupHeader($case['message_id'], $case['name'], true);

    return [
        'ok' => true,
        'result' => [
            'default_is_test' => $ghDefault->getIsTest(),
            'explicit_true_is_test' => $ghTrue->getIsTest(),
        ],
    ];
}

/**
 * @param array<string, mixed> $case
 * @return array<string, mixed>
 */
function runErrorScenario(array $case): array
{
    switch ($case['scenario']) {
        case 'invalid_message_format':
            new MessageFormat($case['input']);
            break;

        case 'invalid_payment_method':
            $pi = new PaymentInformation('PMT-ERR-1', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $pi->setValidPaymentMethods(['TRF']);
            $pi->setPaymentMethod($case['input']);
            break;

        case 'invalid_local_instrument_code':
            $pi = new PaymentInformation('PMT-ERR-2', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $pi->setLocalInstrumentCode($case['input']);
            break;

        case 'invalid_instruction_priority':
            $pi = new PaymentInformation('PMT-ERR-3', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $pi->setInstructionPriority($case['input']);
            break;

        case 'invalid_tx_service_level':
            $tx = new CustomerCreditTransferInformation(100, 'BE00000000000001', 'Jane Van Placeholder');
            $tx->setServiceLevelCode($case['input']);
            break;

        case 'empty_transfer_file':
            $file = new CustomerCreditTransferFile(new GroupHeader('MSG-ERR-1', 'Example Corp'));
            DomBuilderFactory::createDomBuilder($file, 'pain.001.001.09');
            break;

        case 'sct_empty_payment_block':
            $file = new CustomerCreditTransferFile(new GroupHeader('MSG-ERR-2', 'Example Corp'));
            $pi = new PaymentInformation('PMT-EMPTY', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $file->addPaymentInformation($pi);
            DomBuilderFactory::createDomBuilder($file, 'pain.001.001.09');
            break;

        case 'sct_wrong_transfer_type':
            $file = new CustomerCreditTransferFile(new GroupHeader('MSG-ERR-3', 'Example Corp'));
            $pi = new PaymentInformation('PMT-MIX', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $wrongTx = new CustomerDirectDebitTransferInformation(100, 'BE00000000000001', 'Jane Van Placeholder');
            $pi->addTransfer($wrongTx);
            $file->addPaymentInformation($pi);
            DomBuilderFactory::createDomBuilder($file, 'pain.001.001.09');
            break;

        case 'sdd_missing_sequence_type':
            $file = new CustomerDirectDebitTransferFile(new GroupHeader('MSG-ERR-4', 'Example Corp'));
            $pi = new PaymentInformation('PMT-NO-SEQ', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $pi->setCreditorId('BE00ZZZ0000000001');
            $tx = new CustomerDirectDebitTransferInformation(100, 'BE00000000000001', 'Jane Van Placeholder');
            $tx->setMandateId('MNDT-ERR-1');
            $tx->setMandateSignDate(new DateTimeImmutable('2026-01-15'));
            $pi->addTransfer($tx);
            $file->addPaymentInformation($pi);
            DomBuilderFactory::createDomBuilder($file, 'pain.008.001.09');
            break;

        case 'sdd_missing_creditor_id':
            $file = new CustomerDirectDebitTransferFile(new GroupHeader('MSG-ERR-5', 'Example Corp'));
            $pi = new PaymentInformation('PMT-NO-CID', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $pi->setSequenceType(PaymentInformation::S_ONEOFF);
            $tx = new CustomerDirectDebitTransferInformation(100, 'BE00000000000001', 'Jane Van Placeholder');
            $tx->setMandateId('MNDT-ERR-2');
            $tx->setMandateSignDate(new DateTimeImmutable('2026-01-15'));
            $pi->addTransfer($tx);
            $file->addPaymentInformation($pi);
            DomBuilderFactory::createDomBuilder($file, 'pain.008.001.09');
            break;

        case 'sdd_missing_mandate_sign_date':
            $file = new CustomerDirectDebitTransferFile(new GroupHeader('MSG-ERR-5B', 'Example Corp'));
            $pi = new PaymentInformation('PMT-NO-MDATE', 'BE00000000000000', 'TESTBEB0', 'Example Corp');
            $pi->setSequenceType(PaymentInformation::S_ONEOFF);
            $pi->setCreditorId('BE00ZZZ0000000001');
            $tx = new CustomerDirectDebitTransferInformation(100, 'BE00000000000001', 'Jane Van Placeholder');
            $tx->setMandateId('MNDT-ERR-3');
            $pi->addTransfer($tx);
            $file->addPaymentInformation($pi);
            DomBuilderFactory::createDomBuilder($file, 'pain.008.001.09');
            break;

        case 'facade_duplicate_payment':
            $f = TransferFileFacadeFactory::createCustomerCredit('MSG-ERR-6', 'Example Corp');
            $f->addPaymentInfo('batch1', [
                'id' => 'PMT-1',
                'debtorName' => 'Example Corp',
                'debtorAccountIBAN' => 'BE00000000000000',
                'dueDate' => '2026-06-20',
            ]);
            $f->addPaymentInfo('batch1', [
                'id' => 'PMT-2',
                'debtorName' => 'Example Corp',
                'debtorAccountIBAN' => 'BE00000000000000',
                'dueDate' => '2026-06-20',
            ]);
            break;

        case 'facade_unknown_payment':
            $f = TransferFileFacadeFactory::createCustomerCredit('MSG-ERR-7', 'Example Corp');
            $f->addTransfer('missing', [
                'amount' => 100,
                'creditorIban' => 'BE00000000000001',
                'creditorName' => 'Jane Van Placeholder',
                'remittanceInformation' => 'Invoice 1',
            ]);
            break;

        case 'facade_mutate_after_finalize':
            $f = TransferFileFacadeFactory::createCustomerCredit('MSG-ERR-8', 'Example Corp');
            $f->addPaymentInfo('batch1', [
                'id' => 'PMT-1',
                'debtorName' => 'Example Corp',
                'debtorAccountIBAN' => 'BE00000000000000',
                'dueDate' => '2026-06-20',
            ]);
            $f->addTransfer('batch1', [
                'amount' => 100,
                'creditorIban' => 'BE00000000000001',
                'creditorName' => 'Jane Van Placeholder',
                'remittanceInformation' => 'Invoice 1',
            ]);
            $f->asXML();
            $f->addPaymentInfo('batch2', [
                'id' => 'PMT-2',
                'debtorName' => 'Example Corp',
                'debtorAccountIBAN' => 'BE00000000000000',
                'dueDate' => '2026-06-20',
            ]);
            break;

        case 'facade_invalid_due_date':
            $f = TransferFileFacadeFactory::createCustomerCredit('MSG-ERR-9', 'Example Corp');
            $f->addPaymentInfo('batch1', [
                'id' => 'PMT-1',
                'debtorName' => 'Example Corp',
                'debtorAccountIBAN' => 'BE00000000000000',
                'dueDate' => 'not-a-valid-date-xyz',
            ]);
            break;

        case 'xsd_missing_file':
            $builder = new CustomerCreditTransferDomBuilder('pain.001.001.09');
            $builder->validateSchema('/nonexistent/sepa-schema.xsd');
            break;

        default:
            throw new InvalidArgumentException("Unknown error scenario: {$case['scenario']}");
    }

    return ['ok' => true];
}
