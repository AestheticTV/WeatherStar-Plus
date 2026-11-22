@echo off
rem Stops WeatherSTAR Plus service mode (only the copy started with --service; a WeatherSTAR Plus
rem window you have open keeps running).
powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \"Name like 'wsplus%%'\" | Where-Object { $_.CommandLine -like '*--service*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force; 'Stopped the WeatherSTAR Plus service.' }"
pause
