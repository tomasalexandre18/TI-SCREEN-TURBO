# A lancer une seule fois : active le pilote d'ecran virtuel de Parsec et lui ajoute des tailles 4:3.
# Pour tout remettre comme avant : ecran-virtuel.ps1 -Retirer
param([switch]$Retirer)
$ErrorActionPreference = 'Stop'
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) {
    $arguments = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"")
    if ($Retirer) { $arguments += '-Retirer' }
    Start-Process powershell -Verb RunAs -ArgumentList $arguments
    return
}
try {
    $carte = Get-PnpDevice -Class Display | Where-Object { (Get-PnpDeviceProperty -InstanceId $_.InstanceId -KeyName DEVPKEY_Device_HardwareIds).Data -contains 'Root\Parsec\VDA' } | Select-Object -First 1
    if (-not $carte) { throw 'pilote Parsec absent : winget install Parsec.ParsecVDD' }
    $tailles = @(@(960, 720), @(1280, 960), @(640, 480))
    $racine = 'HKLM:\SOFTWARE\Parsec\vdd'
    # le pilote lit les cases 0 a 4 ; celles deja prises ne sont jamais modifiees
    $cases = 0..4 | ForEach-Object { $c = Get-ItemProperty "$racine\$_" -ErrorAction SilentlyContinue; [pscustomobject]@{ N = $_; L = $c.width; H = $c.height; Hz = $c.hz; Libre = -not (Test-Path "$racine\$_") } }
    foreach ($t in $tailles) {
        $existe = $cases | Where-Object { $_.L -eq $t[0] -and $_.H -eq $t[1] -and $_.Hz -eq 60 } | Select-Object -First 1
        if ($Retirer) {
            if ($existe) { Remove-Item "$racine\$($existe.N)"; Write-Host "$($t[0])x$($t[1]) retire" }
        } elseif (-not $existe) {
            $libre = $cases | Where-Object Libre | Select-Object -First 1
            if (-not $libre) { Write-Host "plus de place pour $($t[0])x$($t[1])"; continue }
            $libre.Libre = $false
            New-Item "$racine\$($libre.N)" -Force | Out-Null
            New-ItemProperty "$racine\$($libre.N)" -Name width -Value $t[0] -PropertyType DWord | Out-Null
            New-ItemProperty "$racine\$($libre.N)" -Name height -Value $t[1] -PropertyType DWord | Out-Null
            New-ItemProperty "$racine\$($libre.N)" -Name hz -Value 60 -PropertyType DWord | Out-Null
            Write-Host "$($t[0])x$($t[1]) ajoute"
        }
    }
    if ($Retirer) {
        Disable-PnpDevice -InstanceId $carte.InstanceId -Confirm:$false
        Write-Host 'Pilote desactive, comme avant.'
    } else {
        Enable-PnpDevice -InstanceId $carte.InstanceId -Confirm:$false
        Write-Host "Pilote active : $((Get-PnpDevice -InstanceId $carte.InstanceId).Status)"
    }
} catch {
    Write-Host "Echec : $_" -ForegroundColor Red
}
Read-Host 'Entree pour fermer'
