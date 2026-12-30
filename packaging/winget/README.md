# WinGet

1. Publish and verify an immutable x64 release and its SHA-256.
2. Use wingetcreate to prepare version, installer and locale manifests with publisher, Pick identifier, MIT URL and release URL.
3. Use zip, nested portable, relative file Pick.exe and alias pick. Verify sibling executables, writable configuration and resources.
4. Run winget validate, test installation and removal in a disposable VM and submit to microsoft/winget-pkgs after approval.
