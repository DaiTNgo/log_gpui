# Log viewer: Log Terminal shell integration for PowerShell (7 and 5.1).
# Dot-sourced through -NoExit -Command; the user's profile has run before it.
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$global:__LogHadCommand = $false
$global:__LogOriginalPrompt = $function:prompt

function global:prompt {
  $ok = $?
  $code = $global:LASTEXITCODE
  $esc = [char]27
  $bel = [char]7
  $out = ''
  if ($global:__LogHadCommand) {
    $exit = 0
    if (-not $ok) {
      if ($null -ne $code -and $code -ne 0) { $exit = $code } else { $exit = 1 }
    }
    $out += "$esc]133;D;$exit$bel"
  }
  $global:__LogHadCommand = $false
  $here = (Get-Location).ProviderPath -replace '\\', '/'
  if ($here -notmatch '^/') { $here = "/$here" }
  $out += "$esc]7;file://$env:COMPUTERNAME$([uri]::EscapeUriString($here))$bel"
  $out += "$esc]133;A$bel"
  $shown = & $global:__LogOriginalPrompt
  $global:LASTEXITCODE = $code
  return "$out$shown$esc]133;B$bel"
}

if (Get-Module -Name PSReadLine) {
  Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
    $line = $null
    $cursor = $null
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
    [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
    if ($line.Trim().Length -gt 0) {
      $global:__LogHadCommand = $true
      $text = $line.Trim()
      if ($text.Length -gt 2000) { $text = $text.Substring(0, 2000) }
      [Console]::Out.Write("$([char]27)]133;C;$([uri]::EscapeDataString($text))$([char]7)")
    }
  }
}
