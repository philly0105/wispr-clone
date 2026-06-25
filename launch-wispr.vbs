' Launches the release Wispr Clone binary with no console window.
' Runs launch-wispr.bat hidden (window style 0), without waiting.
' Quit the app from the tray icon's "Quit" menu.
CreateObject("WScript.Shell").Run """C:\Users\aideo\Projects\wispr-clone\launch-wispr.bat""", 0, False
