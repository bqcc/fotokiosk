# Buduje heif.dll: libheif razem z libde265 (HEIC) i dav1d (AVIF), z niezmienionych źródeł.
# Uruchamia się go tylko przy zmianie wersji, bo gotowa biblioteka jest w repozytorium.
# Potrzebne: Visual Studio 2022 z C++, CMake, Git i Python 3.10 albo nowszy.
#
# LGPL pozwala każdemu podmienić tę bibliotekę: wystarczy położyć własny heif.dll obok kiosk.exe.
param([string]$Robocze = "$env:TEMP\fotokiosk-heif")
$ErrorActionPreference = 'Stop'

$zrodla = @(
    @{ nazwa = 'libheif'; adres = 'https://github.com/strukturag/libheif.git'; wersja = 'v1.23.7'
       suma = '12a259a5882dd99d45ec5fc77e296a3b620d1e2e' }
    @{ nazwa = 'libde265'; adres = 'https://github.com/strukturag/libde265.git'; wersja = 'v1.1.3'
       suma = 'ba62bf4cfb3242f3bf0a45617ff09e35236e4d82' }
    @{ nazwa = 'dav1d'; adres = 'https://code.videolan.org/videolan/dav1d.git'; wersja = '1.6.0'
       suma = 'fea5342874fecce9020b0580073962b1e4999b15' }
)

function Invoke-Krok {
    $program, $reszta = $args
    & $program @reszta
    if ($LASTEXITCODE) { throw "Nie powiodło się: $program $reszta" }
}

if (Test-Path $Robocze) { throw "Folder $Robocze już istnieje. Usuń go albo podaj inny w -Robocze." }
New-Item -ItemType Directory $Robocze | Out-Null
Set-Location $Robocze
foreach ($z in $zrodla) {
    Invoke-Krok git -c advice.detachedHead=false clone --quiet --depth 1 --branch $z.wersja $z.adres $z.nazwa
    if ((git -C $z.nazwa rev-parse HEAD) -ne $z.suma) { throw "$($z.nazwa): to nie są te same źródła co poprzednio." }
}

# Środowisko kompilatora z Visual Studio.
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {
    $nazwa, $wartosc = $_ -split '=', 2
    if ($wartosc) { Set-Item "env:$nazwa" $wartosc }
}
Invoke-Krok py -3 -m venv venv
Invoke-Krok venv\Scripts\python -m pip install --quiet --disable-pip-version-check meson==1.13.1 ninja==1.13.0
$env:PATH = "$Robocze\venv\Scripts;$env:PATH"

# Wszystko w jednym pliku i bez osobnych bibliotek Visual C++, których może nie być na kiosku.
$wynik = "$Robocze\wynik"
Invoke-Krok meson setup dav1d\b dav1d --default-library=static --buildtype=release -Db_vscrt=mt -Db_ndebug=true `
    -Denable_tools=false -Denable_tests=false -Denable_examples=false -Dlogging=false "--prefix=$wynik" --libdir=lib
Invoke-Krok meson install -C dav1d\b
$wspolne = '-G', 'Ninja', '-DCMAKE_BUILD_TYPE=Release', '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded',
    '-DCMAKE_POLICY_DEFAULT_CMP0091=NEW', "-DCMAKE_INSTALL_PREFIX=$wynik", "-DCMAKE_PREFIX_PATH=$wynik",
    '-DCMAKE_C_COMPILER=cl', '-DCMAKE_CXX_COMPILER=cl'
Invoke-Krok cmake -S libde265 -B libde265\b @wspolne -DBUILD_SHARED_LIBS=OFF -DENABLE_SDL=OFF -DENABLE_DECODER=OFF
Invoke-Krok cmake --build libde265\b --target install
$env:CXXFLAGS = '/DLIBDE265_STATIC_BUILD'
Invoke-Krok cmake -S libheif -B libheif\b @wspolne -DBUILD_SHARED_LIBS=ON -DENABLE_PLUGIN_LOADING=OFF `
    -DWITH_LIBDE265=ON -DWITH_DAV1D=ON -DWITH_DAV1D_PLUGIN=OFF -DWITH_X265=OFF -DWITH_X264=OFF `
    -DWITH_OpenH264_DECODER=OFF -DWITH_AOM_DECODER=OFF -DWITH_AOM_ENCODER=OFF -DWITH_LIBSHARPYUV=OFF `
    -DWITH_EXAMPLES=OFF -DWITH_GDK_PIXBUF=OFF -DBUILD_TESTING=OFF -DBUILD_DOCUMENTATION=OFF `
    "-DDAV1D_INCLUDE_DIR=$wynik\include" "-DDAV1D_LIBRARY=$wynik\lib\libdav1d.a" `
    "-DLIBDE265_INCLUDE_DIR=$wynik\include" "-DLIBDE265_LIBRARY=$wynik\lib\libde265.lib"
Invoke-Krok cmake --build libheif\b --target install

Copy-Item "$wynik\bin\heif.dll" $PSScriptRoot
foreach ($z in $zrodla) { Copy-Item "$($z.nazwa)\COPYING" "$PSScriptRoot\LICENCJA-$($z.nazwa).txt" }
Set-Location $PSScriptRoot
Write-Host "Gotowe: $PSScriptRoot\heif.dll. Folder $Robocze można usunąć. Sprawdź jeszcze: cargo test -p obraz"
