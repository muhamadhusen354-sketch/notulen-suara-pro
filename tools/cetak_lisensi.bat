@echo off
chcp 65001 >nul
title Mesin Cetak Lisensi - Notulen Suara Pro
color 0B
cd /d "D:\5 APLIKASI\NotulenSuaraPro_source\notulen-pro\tools"

:menu
cls
echo ========================================================
echo        MESIN PENCETAK LISENSI NOTULEN SUARA PRO
echo ========================================================
echo.
set /p "NAMA=1. Masukkan Nama Pengguna / Klien : "
if "%NAMA%"=="" goto menu

echo.
set /p "IDPERANGKAT=2. Masukkan ID Perangkat (kosongkan jika tanpa batas PC): "

echo.
echo 3. Durasi Masa Aktif:
echo    [1] 1 Bulan (30 Hari)
echo    [2] 1 Tahun (365 Hari)
echo    [3] Permanen / Selamanya (0 Hari)
echo    [4] Masukkan Jumlah Hari Manual
echo.
set /p "PILIH_HARI=Pilih nomor (1/2/3/4) [default: 365]: "

set HARI=365
if "%PILIH_HARI%"=="1" set HARI=30
if "%PILIH_HARI%"=="2" set HARI=365
if "%PILIH_HARI%"=="3" set HARI=0
if "%PILIH_HARI%"=="4" (
    set /p "HARI=   Masukkan jumlah hari: "
)

echo.
echo Sedang mencetak kode lisensi...
echo.

set CMD_ARGS=--name "%NAMA%" --days %HARI%
if not "%IDPERANGKAT%"=="" set CMD_ARGS=%CMD_ARGS% --machine "%IDPERANGKAT%"

for /f "delims=" %%i in ('python keygen.py make %CMD_ARGS%') do set KODE=%%i

if "%KODE%"=="" (
    color 0C
    echo Gagal mencetak kode lisensi. Pastikan Python terpasang.
    pause
    goto menu
)

echo ========================================================
echo KODE LISENSI BERHASIL DIBUAT:
echo ========================================================
echo %KODE%
echo.
echo (Kode lisensi telah otomatis DISALIN ke Clipboard / siap Ctrl+V di WA)
echo %KODE%| clip

echo ========================================================
echo.
echo Tekan [C] untuk buat lisensi baru, atau tombol lain untuk keluar.
set /p "LAGI=Pilihan: "
if /i "%LAGI%"=="C" goto menu

exit
