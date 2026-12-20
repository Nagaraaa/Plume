//! The only supported user preferences from the isolated Windows samples.
//! No names from live profiles are saved or logged. A missing, extra or
//! malformed entry vetoes the entire rename, including a nonempty history.
use super::{options, Product, Product::*};
use crate::machine_key;
use sha2::{Digest, Sha256};
use std::ptr;
use windows_sys::Win32::System::Registry::{
    RegEnumValueW, REG_BINARY, REG_DWORD, REG_MULTI_SZ, REG_SZ,
};
use winreg::RegKey;

#[derive(Clone, Copy)]
enum Form {
    Number,
    Zero,
    Layout,
    Blank,
    Fixed(usize),
    Literal(&'static str),
    Dword(u32),
    EmptyList,
    QtDefault(&'static str),
}
use Form::*;

fn accepted(form: Form, kind: u32, data: &[u8]) -> bool {
    match form {
        Number => kind == REG_DWORD && data.len() == 4,
        Zero => kind == REG_DWORD && data == [0; 4],
        Fixed(n) => kind == REG_BINARY && data.len() == n,
        Literal(text) => {
            kind == REG_SZ
                && data
                    .iter()
                    .copied()
                    .eq(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes))
        }
        Dword(n) => kind == REG_DWORD && data == n.to_le_bytes(),
        EmptyList => kind == REG_MULTI_SZ && matches!(data, [0, 0] | [0, 0, 0, 0]),
        QtDefault(digest) => {
            kind == REG_BINARY && crate::residue::hex(&Sha256::digest(data)) == digest
        }
        Blank => kind == REG_SZ && (data.is_empty() || data == [0; 2]),
        Layout => {
            if kind != REG_SZ || data.len() > 512 || !data.len().is_multiple_of(2) {
                return false;
            }
            let Some(text) = data.strip_suffix(&[0, 0]) else {
                return false;
            };
            if text.is_empty() {
                return false;
            }
            let mut digits = 0;
            for pair in text.as_chunks::<2>().0 {
                match pair {
                    [b'0'..=b'9', 0] if digits < 6 => digits += 1,
                    [b',', 0] if digits > 0 => digits = 0,
                    _ => return false,
                }
            }
            digits != 0
        }
    }
}

type Fields = &'static [(Form, &'static [&'static str])];

fn fields(product: Product, child: &str) -> Option<Fields> {
    Some(match (product, child) {
        // Only the observed initial preferences. Qt stores opaque state here
        // too. Equal lengths do not establish that the layout is unchanged.
        (DbBrowser, "databrowser") => &[
            (Literal("false"), &["indent_compact"]),
            (Literal("true"), &["auto_switch_mode", "editor_word_wrap"]),
        ],
        (DbBrowser, "editor") => &[(
            Literal("@Invalid()"),
            &["splitter1_sizes", "splitter2_sizes"],
        )],
        (DbBrowser, "General") => &[
            (Literal("en_US"), &["language"]),
            (EmptyList, &["recentFileList"]),
        ],
        (DbBrowser, "MainWindow") => &[
            (
                QtDefault("b6363b15446071af1f9b6c451fa5f44bb5ca942d4ce6bdc1a2ef1a334f05f198"),
                &["geometry"],
            ),
            (
                QtDefault("0cfd976c7e39430460e0490a50b5f899e54efbcd25c11e0e085b936e09b0dfe0"),
                &["windowState"],
            ),
            (Literal("structure browser pragmas query"), &["openTabs"]),
        ],
        (DbBrowser, "PlotDock") => &[
            (
                QtDefault("18767bd9713744f48f1e9361bfdd54d81796ec25bb17da8a9bb32d6647e466ab"),
                &["splitterSize"],
            ),
            (Dword(1), &["lineType"]),
            (Dword(4), &["pointShape"]),
        ],
        (DbBrowser, "SchemaDock") => &[
            (Literal("true"), &["dropSelectQuery", "dropEnquotedNames"]),
            (Literal("false"), &["dropQualifiedNames"]),
        ],
        (DbBrowser, "SQLLogDock") => &[(Literal("Application"), &["Log"])],
        (WinDirStat, "Cleanups") => &[(Zero, &["Count"])],
        (WinDirStat, "DriveSelect") => &[
            (
                Blank,
                &[
                    "ColumnOrder",
                    "ColumnVisibility",
                    "ColumnWidths",
                    "FilteringExcludeDirs",
                    "FilteringExcludeFiles",
                    "FilteringIncludeDirs",
                    "FilteringIncludeFiles",
                    "SelectDrivesDrives",
                    "SelectDrivesFolder",
                ],
            ),
            (Number, &["FolderHistoryCount", "SelectDrivesRadio"]),
            (Fixed(16), &["WindowRect"]),
        ],
        (WinDirStat, "DupeView") => &[
            (Number, &["ScanForDuplicates"]),
            (Layout, &["ColumnOrder", "ColumnVisibility", "ColumnWidths"]),
        ],
        (WinDirStat, "ExtView") => {
            &[(Layout, &["ColumnOrder", "ColumnVisibility", "ColumnWidths"])]
        }
        (WinDirStat, "FileTreeView") => &[
            (
                Number,
                &[
                    "FileTreeColorCount",
                    "ShowTimeSpent",
                    "SizeProportionIndent",
                    "UseAbsolutePercentages",
                ],
            ),
            (Layout, &["ColumnOrder", "ColumnVisibility", "ColumnWidths"]),
            (
                Fixed(4),
                &[
                    "FileTreeColor0",
                    "FileTreeColor1",
                    "FileTreeColor2",
                    "FileTreeColor3",
                    "FileTreeColor4",
                    "FileTreeColor5",
                    "FileTreeColor6",
                    "FileTreeColor7",
                ],
            ),
        ],
        (WinDirStat, "Options") => &[
            (
                Number,
                &[
                    "AutoElevate",
                    "AutoMapDrivesWhenElevated",
                    "AutomaticallyResizeColumns",
                    "ConfigPage",
                    "DarkMode",
                    "ExcludeDropboxIgnored",
                    "ExcludeHiddenDirectory",
                    "ExcludeHiddenFile",
                    "ExcludeJunctions",
                    "ExcludeProtectedDirectory",
                    "ExcludeProtectedFile",
                    "ExcludeSymbolicLinksDirectory",
                    "ExcludeSymbolicLinksFile",
                    "ExcludeVolumeMountPoints",
                    "FileHashAlgorithm",
                    "FilteringMaxAgeComparison",
                    "FilteringMaxAgeDays",
                    "FilteringSizeComparison",
                    "FilteringSizeMinimum",
                    "FilteringSizeUnits",
                    "FilteringUseRegex",
                    "FollowVolumeMountPoints",
                    "FontSizePercent",
                    "GroupUnregisteredTypes",
                    "LanguageId",
                    "LargeFileCount",
                    "LayoutPermutation",
                    "LayoutTopology",
                    "ListFullRowSelection",
                    "ListGrid",
                    "ListStripes",
                    "MinimizeViewThreshold",
                    "PacmanAnimation",
                    "ProcessHardlinks",
                    "ProcessPriority",
                    "SampleLargeFiles",
                    "ScanningThreads",
                    "ShowCreateHardlinkPrompt",
                    "ShowDeletePermanentlyWarning",
                    "ShowDeleteToRecycleBinWarning",
                    "ShowDisableHibernatePrompt",
                    "ShowDismCleanupPrompt",
                    "ShowDismResetPrompt",
                    "ShowDupeDetectionCloudLinksWarning",
                    "ShowElevationPrompt",
                    "ShowEmptyRecycleBinPrompt",
                    "ShowFileTypes",
                    "ShowFreeSpace",
                    "ShowMicrosoftProgress",
                    "ShowRemoveEmptyFoldersPrompt",
                    "ShowRemoveMotwPrompt",
                    "ShowRemoveShadowCopiesPrompt",
                    "ShowSetDatesPrompt",
                    "ShowStatusBar",
                    "ShowTimeSeconds",
                    "ShowToolBar",
                    "ShowUnknown",
                    "SkipDupeDetectionCloudLinks",
                    "ToolBarSizePercent",
                    "UseBackupRestore",
                    "UseDrawTextCache",
                    "UseFastScanEngine",
                    "UseSizeSuffixes",
                    "UseWindowsLocaleSetting",
                ],
            ),
            (Fixed(8), &["MainSplitterPos", "SubSplitterPos"]),
            (Fixed(44), &["MainWindowPlacement"]),
            (Fixed(16), &["AboutWindowRect"]),
        ],
        (WinDirStat, "PermissionsView") => &[
            (
                Blank,
                &[
                    "ColorAccount0",
                    "ColorAccount1",
                    "ColorAccount2",
                    "ColorAccount3",
                    "ColorAccount4",
                    "ExcludeRegex",
                ],
            ),
            (Layout, &["ColumnOrder", "ColumnVisibility", "ColumnWidths"]),
            (
                Number,
                &[
                    "ColorLevel0",
                    "ColorLevel1",
                    "ColorLevel2",
                    "ColorLevel3",
                    "ColorLevel4",
                ],
            ),
            (
                Fixed(4),
                &["Color0", "Color1", "Color2", "Color3", "Color4"],
            ),
        ],
        (WinDirStat, "SearchView") => &[
            (
                Number,
                &[
                    "SearchCase",
                    "SearchHistoryCount",
                    "SearchIncludeFiles",
                    "SearchIncludeFolders",
                    "SearchMaxResults",
                    "SearchPhysicalUnits",
                    "SearchRegex",
                    "SearchSizeUnits",
                    "SearchWholePhrase",
                ],
            ),
            (Layout, &["ColumnOrder", "ColumnVisibility", "ColumnWidths"]),
            (Fixed(16), &["WindowRect"]),
            (
                Blank,
                &[
                    "SearchHistory",
                    "SearchOwner",
                    "SearchPhysicalMaximum",
                    "SearchPhysicalMinimum",
                    "SearchSizeMaximum",
                    "SearchSizeMinimum",
                    "SearchTerm",
                ],
            ),
        ],
        (WinDirStat, "TopView") => {
            &[(Layout, &["ColumnOrder", "ColumnVisibility", "ColumnWidths"])]
        }
        (WinDirStat, "TreeMapView") => &[
            (
                Number,
                &[
                    "GraphPaneStyle",
                    "ShowVisualization",
                    "TreeMapAmbientLightPercent",
                    "TreeMapBrightness",
                    "TreeMapContrastLabels",
                    "TreeMapFolderFramesDrawThreshold",
                    "TreeMapGrid",
                    "TreeMapHeightFactor",
                    "TreeMapLightSourceX",
                    "TreeMapLightSourceY",
                    "TreeMapMaxDepth",
                    "TreeMapSaturation",
                    "TreeMapScaleFactor",
                    "TreeMapShowExtensions",
                    "TreeMapShowFolderFrames",
                    "TreeMapStyle",
                    "TreeMapUseLogicalSize",
                ],
            ),
            (Fixed(4), &["TreeMapGridColor", "TreeMapHighlightColor"]),
            (Blank, &["TreeMapCustomPreset"]),
        ],
        (WinDirStat, "Watcher") => &[
            (Number, &["AutoScroll"]),
            (Layout, &["ColumnOrder", "ColumnVisibility", "ColumnWidths"]),
        ],
        (HeidiSql, "") => &[
            (
                Number,
                &[
                    "DoUsageStatistics",
                    "MainWinHeight",
                    "MainWinOnMonitor",
                    "MainWinWidth",
                    "Updatecheck",
                ],
            ),
            (
                Layout,
                &[
                    "ColPositions_MainForm.ListCommandStats",
                    "ColPositions_MainForm.ListDatabases",
                    "ColPositions_MainForm.ListProcessList",
                    "ColPositions_MainForm.ListStatus",
                    "ColPositions_MainForm.ListTables",
                    "ColPositions_MainForm.ListVariables",
                    "ColSort_MainForm.ListCommandStats",
                    "ColSort_MainForm.ListDatabases",
                    "ColSort_MainForm.ListProcessList",
                    "ColSort_MainForm.ListStatus",
                    "ColSort_MainForm.ListTables",
                    "ColSort_MainForm.ListVariables",
                    "ColWidths_MainForm.ListCommandStats",
                    "ColWidths_MainForm.ListDatabases",
                    "ColWidths_MainForm.ListProcessList",
                    "ColWidths_MainForm.ListStatus",
                    "ColWidths_MainForm.ListTables",
                    "ColWidths_MainForm.ListVariables",
                    "ColsVisible_MainForm.ListCommandStats",
                    "ColsVisible_MainForm.ListDatabases",
                    "ColsVisible_MainForm.ListProcessList",
                    "ColsVisible_MainForm.ListStatus",
                    "ColsVisible_MainForm.ListTables",
                    "ColsVisible_MainForm.ListVariables",
                ],
            ),
        ],
        _ => return None,
    })
}

const VIEWS: &[&str] = &[
    "Cleanups",
    "DriveSelect",
    "DupeView",
    "ExtView",
    "FileTreeView",
    "Options",
    "PermissionsView",
    "SearchView",
    "TopView",
    "TreeMapView",
    "Watcher",
];

fn preferences(key: &RegKey, fields: Fields) -> Option<()> {
    let count: usize = fields.iter().map(|(_, names)| names.len()).sum();
    let info = key.query_info().ok()?;
    if info.sub_keys != 0
        || info.values as usize != count
        || info.max_value_name_len >= 96
        || info.max_value_len > 1024
    {
        return None;
    }
    let mut remaining = std::collections::BTreeMap::new();
    for &(form, names) in fields {
        for &name in names {
            remaining.insert(name, form);
        }
    }
    for i in 0..info.values {
        let mut name = [0u16; 96];
        let mut data = [0u8; 1024];
        let mut name_length = name.len() as u32;
        let mut size = data.len() as u32;
        let mut kind = 0;
        // SAFETY: name_length counts UTF-16 units, size counts writable bytes.
        // On concurrent growth or replacement reject without retrying.
        let result = unsafe {
            RegEnumValueW(
                key.raw_handle(),
                i,
                name.as_mut_ptr(),
                &mut name_length,
                ptr::null(),
                &mut kind,
                data.as_mut_ptr(),
                &mut size,
            )
        };
        if result != 0 {
            return None;
        }
        let name = String::from_utf16(name.get(..name_length as usize)?).ok()?;
        let form = remaining.remove(name.as_str())?;
        if !accepted(form, kind, data.get(..size as usize)?) {
            return None;
        }
    }
    (remaining.is_empty() && options::modified(&info) == options::modified(&key.query_info().ok()?))
        .then_some(())
}

fn container(key: &RegKey, children: u32) -> Option<()> {
    let info = key.query_info().ok()?;
    (info.values == 0 && info.sub_keys == children).then_some(())
}

fn child(key: &RegKey, name: &str) -> Option<RegKey> {
    let sub = options::open(key, name, 0)?;
    (machine_key::ordinary_name(&sub)?.rsplit('\\').next() == Some(name)).then_some(sub)
}

pub(in super::super) fn validate(product: Product, key: &RegKey) -> Option<()> {
    machine_key::ordinary_name(key)?;
    match product {
        DbBrowser => {
            let sections = [
                "databrowser",
                "editor",
                "General",
                "MainWindow",
                "PlotDock",
                "SchemaDock",
                "SQLLogDock",
            ];
            container(key, sections.len() as u32)?;
            for name in sections {
                preferences(&child(key, name)?, fields(product, name)?)?;
            }
            Some(())
        }
        HeidiSql => preferences(key, fields(product, "")?),
        KDiff3 => {
            container(key, 1)?;
            let ext = child(key, "diff-ext")?;
            container(&ext, 1)?;
            container(&child(&ext, "history")?, 0)
        }
        WinDirStat => {
            container(key, VIEWS.len() as u32)?;
            for name in VIEWS {
                preferences(&child(key, name)?, fields(product, name)?)?;
            }
            Some(())
        }
    }
}

#[cfg(test)]
#[path = "registry_product_tests.rs"]
mod tests;
