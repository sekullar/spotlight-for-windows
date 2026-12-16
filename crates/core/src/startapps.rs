//! Every app the Start menu shows (classic and Microsoft Store), straight from the Shell. The 1.x version started PowerShell
//! (`Get-StartApps`) for this, which took seconds and a whole extra process.

#[cfg(windows)]
pub fn list() -> Vec<(String, String)> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem, KF_FLAG_DEFAULT,
        SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    };

    fn text(p: PWSTR) -> String {
        let s = unsafe { p.to_string().unwrap_or_default() };
        unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
        s
    }

    let mut out = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None::<HANDLE>) else {
            return out;
        };
        let Ok(en) = folder.BindToHandler::<_, IEnumShellItems>(None::<&windows::Win32::System::Com::IBindCtx>, &BHID_EnumItems) else {
            return out;
        };
        loop {
            let mut items: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            if en.Next(&mut items, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = items[0].take() else { break };
            let (Ok(name), Ok(parse)) = (
                item.GetDisplayName(SIGDN_NORMALDISPLAY),
                item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING),
            ) else {
                continue;
            };
            let (name, parse) = (text(name), text(parse));
            if !name.is_empty() && !parse.is_empty() {
                out.push((name, format!("shell:AppsFolder\\{}", parse)));
            }
        }
    }
    out
}

#[cfg(not(windows))]
pub fn list() -> Vec<(String, String)> {
    Vec::new()
}
