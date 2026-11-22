@echo off
rem Starts WeatherSTAR Plus in service mode: no window; it hosts the web version (web\dist) for
rem this computer and the others on the network, and relays every weather request (NWS, radar,
rem satellite, FAA airport delays) for it. Its log is %APPDATA%\WeatherStarPlus\service.log.
rem Stop it with stop-service.cmd.
set EXE=%~dp0wsplus.exe
if not exist "%EXE%" set EXE=%~dp0target\release\wsplus.exe
if not exist "%EXE%" set EXE=%~dp0target\debug\wsplus.exe
start "" "%EXE%" --service 8080
echo WeatherSTAR Plus service started.
echo Open http://localhost:8080/ here, or http://THIS-COMPUTER'S-ADDRESS:8080/ from another computer.
echo (If port 8080 is taken it uses the next free one; the log says which.)
pause
