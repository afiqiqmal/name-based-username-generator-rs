<?php
// Exports the PHP package's behaviour as tests/fixtures/parity.json.
// Usage: php scripts/export-parity.php ../name-based-username-generator scripts/edge-names.json > tests/fixtures/parity.json
$root = $argv[1];
require $root.'/vendor/autoload.php';
use Afiqiqmal\UsernameGenerator\{UsernameGenerator, NameOrder};

$cases = [];
$add = function (string $name, array $options, string $group, bool $exact) use (&$cases) {
    $key = $name.'|'.json_encode($options);
    if (!isset($cases[$key])) $cases[$key] = compact('name', 'options', 'group', 'exact');
};
foreach (require $root.'/tests/Fixtures/world-names.php' as $culture => $c) {
    $opts = [];
    foreach ($c['options'] ?? [] as $m => $args) $opts[$m] = array_map(fn ($a) => $a instanceof NameOrder ? $a->name : $a, $args);
    foreach ($c['given'] as $g => $_) foreach ($c['family'] as $f => $__)
        $add(strtr($c['format'], ['{given}' => $g, '{family}' => $f]), $opts, $culture, true);
}
foreach (require $root.'/tests/Fixtures/other-scripts.php' as $script => $c)
    foreach ($c['given'] as $g) foreach ($c['family'] as $f) $add("$g $f", [], $script, false);
// String literals from the other test files that look like names.
foreach (['AsianNamesTest', 'NameParserTest', 'UsernameGeneratorTest'] as $file) {
    preg_match_all("/'((?:[^'\\\\]|\\\\.)*)'/u", file_get_contents("$root/tests/$file.php"), $m);
    foreach ($m[1] as $s) {
        $s = stripslashes($s);
        if (preg_match('/^[\p{L}\p{M}][\p{L}\p{M}\s.,\'’"()\/·・\-]*$/u', $s) && (str_contains($s, ' ') || preg_match('/[^\x00-\x7F]/', $s)) && !str_contains($s, '{'))
            $add($s, [], $file, true);
    }
}
$extra = json_decode(file_get_contents($argv[2] ?? 'php://memory') ?: '[]', true) ?: [];
foreach ($extra as $s) $add($s, [], 'edge', true);

$out = [];
foreach ($cases as $c) {
    $dot = UsernameGenerator::make()->separator('.')->length(1, 64)->maxAttempts(1000);
    $plain = UsernameGenerator::make();
    foreach ($c['options'] as $m => $args) {
        $args = array_map(fn ($a) => is_string($a) && defined(NameOrder::class.'::'.$a) ? constant(NameOrder::class.'::'.$a) : $a, $args);
        $dot = $dot->{$m}(...$args); $plain = $plain->{$m}(...$args);
    }
    $p = $dot->parse($c['name']);
    $c['parsed'] = ['given' => $p->given, 'middle' => $p->middle, 'family' => $p->family, 'patronymic' => $p->patronymic, 'order' => $p->order->name];
    $c['dotted'] = $dot->suggest($c['name'], 9);
    $c['plain'] = $plain->suggest($c['name'], 5);
    $c['dialects'] = [
        $plain->chineseDialect(Afiqiqmal\UsernameGenerator\ChineseDialect::Hokkien)->suggest($c['name'], 3),
        $plain->chineseDialect(Afiqiqmal\UsernameGenerator\ChineseDialect::Cantonese)->suggest($c['name'], 3),
    ];
    $c['display'] = $plain->displayName($c['name']);
    $c['initials'] = [$plain->initials($c['name']), $plain->initials($c['name'], 3)];
    $check = $plain->check($c['name'], $c['name'], 3);
    $c['check'] = ['username' => $check->username, 'available' => $check->available, 'problems' => $check->problems, 'suggestions' => $check->suggestions];
    $c["options"] = (object) $c["options"]; $out[] = $c;
}
echo json_encode($out, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES), "\n";
fwrite(STDERR, count($out)." cases\n");
