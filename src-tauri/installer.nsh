; Menghapus pendaftaran integrasi browser saat FusionGet dicopot.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\com.fusionget.host"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\com.fusionget.host"
  DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\com.fusionget.host"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.fusionget.host"
!macroend
