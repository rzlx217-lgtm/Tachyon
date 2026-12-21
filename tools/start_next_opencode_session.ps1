param(
    [string]$ProjectDirectory = (Split-Path -Parent $PSScriptRoot),
    [string]$HandoffFile = (Join-Path $PSScriptRoot '.tachyon-session-handoff.md'),
    [switch]$DryRun,
    [switch]$Child
)

$ErrorActionPreference = 'Stop'

$project = (Resolve-Path -LiteralPath $ProjectDirectory).Path
$handoff = (Resolve-Path -LiteralPath $HandoffFile).Path
if (-not (Get-Command opencode -ErrorAction SilentlyContinue)) {
    throw 'OpenCode CLI was not found on PATH.'
}

$prompt = @"
Fresh Tachyon work session. Do not compact or continue the previous chat.
Read AGENTS.md, docs/tachyon/aeronautics-port.md, and this local handoff file first:
$handoff
Then inspect git status and continue the handoff's NEXT SESSION TASK. Preserve existing working changes. Update the handoff with verified progress before finishing.
"@

if ($DryRun) {
    Write-Output "Project: $project"
    Write-Output "Handoff: $handoff"
    Write-Output 'Command: opencode --prompt <new-session-handoff> <project-directory>'
    Write-Output $prompt
    exit 0
}

if (-not $Child) {
    $powershell = Join-Path $PSHOME 'powershell.exe'
    $arguments = '-ExecutionPolicy Bypass -File "{0}" -Child -ProjectDirectory "{1}" -HandoffFile "{2}"' -f `
        $PSCommandPath, $project, $handoff
    Start-Process -FilePath $powershell -ArgumentList $arguments -WorkingDirectory $project | Out-Null
    Write-Output 'Opened a new OpenCode session window with the Tachyon handoff prompt.'
    exit 0
}

Set-Location -LiteralPath $project
& opencode --prompt $prompt $project
exit $LASTEXITCODE
