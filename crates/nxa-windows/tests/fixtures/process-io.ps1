$ErrorActionPreference = 'Stop';
$stdin = [Console]::OpenStandardInput();
if ($stdin.ReadByte() -ne 110 -or $stdin.ReadByte() -ne -1) { exit 50 };
$stdout = [Console]::OpenStandardOutput();
$stderr = [Console]::OpenStandardError();
$outPrefix = [Text.Encoding]::ASCII.GetBytes('out:');
$errPrefix = [Text.Encoding]::ASCII.GetBytes('err:');
$stdout.Write($outPrefix, 0, $outPrefix.Length);
$stderr.Write($errPrefix, 0, $errPrefix.Length);
$data = New-Object byte[] 4096;
for ($i = 0; $i -lt 32; $i++) {
    $stdout.Write($data, 0, $data.Length);
    $stderr.Write($data, 0, $data.Length)
};
$stdout.Flush();
$stderr.Flush();
