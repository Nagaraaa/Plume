//! Exports always use the validated inventory, in the order chosen in the interface.
use crate::{actions::csv_field, app, cleanup, native, tracking::ResultSet, Res, SCAN};
use std::io::Write;

struct Report {
    title: &'static str,
    headings: Vec<&'static str>,
    rows: Vec<Vec<String>>,
}
fn bytes(n: u64) -> String {
    if n == 0 {
        String::new()
    } else {
        n.to_string()
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn tab_field(s: &str) -> String {
    let mut field = s.replace(['\r', '\n', '\t'], " ");
    // Tab-separated reports are often pasted into a spreadsheet.
    if field.trim_start().starts_with(['=', '+', '-', '@']) {
        field.insert(0, '\'');
    }
    field
}
impl Report {
    fn render(&self, format: &str) -> Res<String> {
        let header: Vec<_> = self.headings.iter().map(|x| x.to_string()).collect();
        let body = std::iter::once(&header).chain(self.rows.iter());
        match format {
            "csv" | "txt" => {
                let mut out = String::from("\u{feff}");
                for row in body {
                    if format == "csv" {
                        out.push_str(
                            &row.iter()
                                .map(|field| csv_field(field))
                                .collect::<Vec<_>>()
                                .join(";"),
                        );
                    } else {
                        out.push_str(
                            &row.iter()
                                .map(|field| tab_field(field))
                                .collect::<Vec<_>>()
                                .join("\t"),
                        );
                    }
                    out.push_str("\r\n");
                }
                Ok(out)
            }
            "html" => {
                let mut out = format!(
                    r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{0} · Plume</title>
<style>body{{margin:4%;font:14px/1.5 "Segoe UI",sans-serif;color:#172127}}h1{{font-size:23px;margin:6px 0 24px}}small{{color:#006c55;font-weight:600}}table{{border-collapse:collapse;width:100%}}td,th{{text-align:left;padding:9px 12px;vertical-align:top;overflow-wrap:anywhere;border-bottom:1px solid #dfe5e7}}th{{background:#edf5f2;position:sticky;top:0}}tr:nth-child(even){{background:#fafbfc}}tr{{break-inside:avoid}}</style></head>
<body><small>Plume · {1}</small><h1>{0} ({2})</h1><table><thead>"#,
                    self.title,
                    chrono::Local::now().format("%d/%m/%Y"),
                    self.rows.len()
                );
                for (i, row) in body.enumerate() {
                    let tag = if i == 0 { "th" } else { "td" };
                    out.push_str("<tr>");
                    for field in row {
                        out.push_str(&format!("<{tag}>{}</{tag}>", escape(field)))
                    }
                    out.push_str("</tr>");
                    if i == 0 {
                        out.push_str("</thead><tbody>")
                    }
                }
                out.push_str("</tbody></table></body></html>");
                Ok(out)
            }
            _ => Err("Format inconnu.".into()),
        }
    }
    fn save(self, format: &str) -> Res<String> {
        let content = self.render(format)?;
        let Some(path) = rfd::FileDialog::new()
            .set_title("Enregistrer le rapport")
            .set_file_name(format!("{}.{}", self.title, format))
            .add_filter(format.to_uppercase(), &[format])
            .save_file()
        else {
            return Ok(String::new());
        };
        if !native::local(&path)
            || path
                .extension()
                .is_none_or(|x| !x.eq_ignore_ascii_case(format))
        {
            return Err(format!(
                "Choisissez un fichier .{format} sur un lecteur local."
            ));
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    "Ce nom est déjà utilisé.".to_string()
                } else {
                    e.to_string()
                }
            })?;
        file.write_all(content.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        Ok("Rapport enregistré.".into())
    }
}
fn catalog(ids: Vec<String>, columns: &[String]) -> Res<Report> {
    let fields = [
        ("name", "Application"),
        ("publisher", "Éditeur"),
        ("version", "Version"),
        ("kind", "Type"),
        ("bytes", "Taille déclarée (octets)"),
        ("when", "Installation"),
        ("scope", "Portée"),
    ];
    let enabled = fields
        .iter()
        .enumerate()
        .filter(|(_, (k, _))| {
            matches!(*k, "name" | "kind" | "scope") || columns.iter().any(|c| c == *k)
        })
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    let mut rows = Vec::new();
    for id in ids {
        let a = app(&id)?;
        let values = [
            a.name,
            a.publisher,
            a.version,
            a.kind,
            bytes(a.bytes),
            a.when,
            a.scope,
        ];
        rows.push(enabled.iter().map(|i| values[*i].clone()).collect())
    }
    Ok(Report {
        title: "Applications",
        headings: enabled.iter().map(|i| fields[*i].1).collect(),
        rows,
    })
}
fn results(ids: Vec<String>, vault: bool) -> Res<Report> {
    let pool = if vault {
        cleanup::saved()?
    } else {
        SCAN.lock().unwrap().clone()
    };
    let map = pool
        .iter()
        .map(|it| (&it.id, it))
        .collect::<std::collections::HashMap<_, _>>();
    let mut rows = Vec::new();
    for id in ids {
        let it = map
            .get(&id)
            .ok_or("Liste modifiée. Relancez la recherche.")?;
        rows.push(vec![
            it.category.clone(),
            it.path.clone(),
            bytes(it.bytes),
            if it.partial {
                "Partielle".to_string()
            } else {
                String::new()
            },
            if vault {
                it.date.clone()
            } else {
                it.note.clone()
            },
        ]);
    }
    Ok(Report {
        title: if vault { "Quarantaine" } else { "Résultats" },
        headings: vec![
            "Type",
            "Chemin",
            "Taille (octets)",
            "Mesure",
            if vault { "Date" } else { "Détail" },
        ],
        rows,
    })
}
fn tracking(ids: &[String], current: Option<&ResultSet>) -> Res<Report> {
    let expired = "Le rapport a changé. Rouvrez le suivi.";
    let data = current.ok_or(expired)?;
    let source = &data.report;
    if ids.len() > source.items.len()
        || data
            .verification
            .as_ref()
            .is_some_and(|v| v.states.len() != source.items.len())
    {
        return Err(expired.into());
    }
    let mut rows = Vec::with_capacity(ids.len());
    for id in ids {
        let (token, index) = id.split_once(':').ok_or(expired)?;
        let index = index.parse::<usize>().map_err(|_| expired)?;
        if token != data.id || *id != format!("{token}:{index}") {
            return Err(expired.into());
        }
        let item = source.items.get(index).ok_or(expired)?;
        let kind = match item.kind {
            "registration" => "Application",
            "registry" => "Registre",
            "directory" => "Dossier",
            "file" => "Fichier",
            _ => return Err(expired.into()),
        };
        let change = match item.change {
            "added" => "Ajout",
            "removed" => "Retrait",
            "changed" => "Modification",
            _ => return Err(expired.into()),
        };
        let mut row = vec![
            change.into(),
            kind.into(),
            item.path.clone(),
            if item.kind == "file" {
                item.bytes.to_string()
            } else {
                String::new()
            },
            source.before.started_at.clone(),
            source.after.started_at.clone(),
            if source.before.partial || source.after.partial {
                "Partielle".into()
            } else {
                String::new()
            },
            if source.truncated {
                "Tronquée".into()
            } else {
                String::new()
            },
        ];
        if let Some(check) = &data.verification {
            let state = match (item.change, check.states[index]) {
                ("added", Some("present")) => "Présent",
                ("added", Some("absent")) => "Absent",
                ("added", Some("unknown")) => "Indéterminé",
                ("removed" | "changed", None) => "",
                _ => return Err(expired.into()),
            };
            row.extend([
                state.into(),
                if state.is_empty() {
                    String::new()
                } else {
                    check.checked_at.clone()
                },
                if check.partial && !state.is_empty() {
                    "Partielle".into()
                } else {
                    String::new()
                },
            ]);
        }
        rows.push(row);
    }
    let mut headings = vec![
        "Changement",
        "Type",
        "Chemin",
        "Taille (octets)",
        "Avant",
        "Après",
        "Mesure",
        "Liste",
    ];
    if data.verification.is_some() {
        headings.extend(["Présence du chemin", "Vérifié le", "Vérification"]);
    }
    Ok(Report {
        title: "Changements observés",
        headings,
        rows,
    })
}

fn check_selection(ids: &[String]) -> Res<()> {
    if ids.is_empty() || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len() {
        return Err("Sélection invalide.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn export_list(
    ids: Vec<String>,
    format: String,
    source: String,
    columns: Vec<String>,
) -> Res<String> {
    check_selection(&ids)?;
    let report = match source.as_str() {
        "catalog" => catalog(ids, &columns)?,
        "watch" => tracking(&ids, crate::tracking::last().as_deref())?,
        "results" | "vault" => results(ids, source == "vault")?,
        _ => return Err("Source inconnue.".into()),
    };
    report.save(&format)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn report() -> Report {
        Report {
            title: "Test",
            headings: vec!["Nom", "Clé"],
            rows: vec![vec!["<script> & Éditeur".into(), "=1+2\t\n".into()]],
        }
    }
    #[test]
    fn offline_html_contains_only_escaped_data() {
        let html = report().render("html").unwrap();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt; &amp; Éditeur"));
        assert!(html.contains("default-src 'none'"));
    }
    #[test]
    fn tabular_formats_and_extensions() {
        assert!(report().render("csv").unwrap().contains("\"'=1+2  \""));
        let text = report().render("txt").unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.lines().all(|l| l.matches('\t').count() == 1));
        assert!(text.contains("\t'=1+2  \r\n"));
        assert_eq!(tab_field("\t@demo"), "' @demo");
        assert_eq!(tab_field("a-b"), "a-b");
        assert!(report().render("exe").is_err());
    }

    fn measurement() -> ResultSet {
        use crate::watch::{Change, Summary};
        ResultSet {
            id: "measurement-2".into(),
            verification: None,
            report: crate::watch::Report {
                previous: Default::default(),
                before: Summary {
                    started_at: "14/12/2026 10:15:00".into(),
                    scanned: 50,
                    partial: false,
                },
                after: Summary {
                    started_at: "14/12/2026 10:15:30".into(),
                    scanned: 52,
                    partial: true,
                },
                added: 3,
                changed: 1,
                removed: 1,
                truncated: true,
                items: vec![
                    Change {
                        path: r"HKCU\Software\Demo & Tests".into(),
                        kind: "registry",
                        change: "changed",
                        bytes: 0,
                    },
                    Change {
                        path: r"C:\Demo\removed.exe".into(),
                        kind: "file",
                        change: "removed",
                        bytes: 42,
                    },
                    Change {
                        path: r"HKCU\Software\Uninstall\Example".into(),
                        kind: "registration",
                        change: "added",
                        bytes: 0,
                    },
                    Change {
                        path: r"C:\Demo".into(),
                        kind: "directory",
                        change: "added",
                        bytes: 0,
                    },
                ],
            },
        }
    }

    #[test]
    fn watch_export_requires_current_token_and_canonical_indices() {
        let current = measurement();
        let good = "measurement-2:0".to_owned();
        assert!(check_selection(&[]).is_err());
        assert!(check_selection(&[good.clone(), good.clone()]).is_err());
        assert!(tracking(std::slice::from_ref(&good), None).is_err());
        for invalid in [
            "measurement-1:0",
            "measurement-2",
            "measurement-2:",
            "measurement-2:+1",
            "measurement-2:01",
            "measurement-2:-1",
            "measurement-2: 1",
            "measurement-2:1:0",
            "measurement-2:4",
            "measurement-2:18446744073709551616",
            "C:\\Demo",
        ] {
            let ids = [good.clone(), invalid.to_owned()];
            assert!(tracking(&ids, Some(&current)).is_err(), "{invalid}");
        }
    }

    #[test]
    fn watch_export_preserves_original_indices_order_and_limits() {
        let current = measurement();
        let ids = [2, 1, 0].map(|i| format!("measurement-2:{i}"));
        let table = tracking(&ids, Some(&current)).unwrap();
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0][0], "Ajout");
        assert_eq!(table.rows[0][1], "Application");
        assert_eq!(table.rows[0][3], "");
        assert_eq!(table.rows[1][0], "Retrait");
        assert_eq!(table.rows[1][2], r"C:\Demo\removed.exe");
        assert_eq!(table.rows[1][3], "42");
        assert_eq!(table.rows[2][0], "Modification");
        assert_eq!(table.rows[2][1], "Registre");
        for row in &table.rows {
            assert_eq!(row.len(), table.headings.len());
            assert_eq!(row[4], current.report.before.started_at);
            assert_eq!(row[5], current.report.after.started_at);
            assert_eq!(row[6], "Partielle");
            assert_eq!(row[7], "Tronquée");
        }
        for format in ["html", "txt", "csv"] {
            let out = table.render(format).unwrap();
            assert!(!out.contains("measurement-2"));
            assert!(!out.contains("Dossier"));
            assert!(out.contains("Partielle") && out.contains("Tronquée"));
            if format == "html" {
                assert!(out.contains("Demo &amp; Tests"));
            } else {
                assert_eq!(out.lines().count(), 4);
            }
        }
    }

    #[test]
    fn watch_export_distinguishes_empty_files_and_directories() {
        let mut current = measurement();
        current.report.after.partial = false;
        current.report.truncated = false;
        current.report.items[1].bytes = 0;
        let ids = ["measurement-2:1".into(), "measurement-2:3".into()];
        let table = tracking(&ids, Some(&current)).unwrap();
        assert_eq!(table.rows[0][3], "0");
        assert_eq!(table.rows[1][1], "Dossier");
        assert_eq!(table.rows[1][3], "");
        assert!(table
            .rows
            .iter()
            .all(|row| row[6].is_empty() && row[7].is_empty()));
    }

    #[test]
    fn verification_export_uses_original_row_positions_and_rejects_misalignment() {
        let mut current = measurement();
        let ids = [3, 0, 2].map(|i| format!("measurement-2:{i}"));
        let initial = tracking(&ids, Some(&current)).unwrap();
        assert_eq!(initial.headings.len(), 8);
        current.verification = Some(crate::watch::Verification {
            checked_at: "14/12/2026 10:17:23".into(),
            partial: true,
            states: vec![None, None, Some("absent"), Some("unknown")],
        });
        let checked = tracking(&ids, Some(&current)).unwrap();
        assert_eq!(checked.headings.len(), 11);
        assert_eq!(checked.rows[0][8], "Indéterminé");
        assert_eq!(checked.rows[0][9], "14/12/2026 10:17:23");
        assert_eq!(checked.rows[0][10], "Partielle");
        assert!(checked.rows[1][8..].iter().all(String::is_empty));
        assert_eq!(checked.rows[2][8], "Absent");
        for (original, row) in initial.rows.iter().zip(&checked.rows) {
            assert_eq!(original.as_slice(), &row[..8]);
            assert_eq!(row.len(), checked.headings.len());
        }
        for format in ["csv", "html", "txt"] {
            let content = checked.render(format).unwrap();
            assert!(content.contains("Présence du chemin"));
            assert!(content.contains("Indéterminé"));
        }
        current.verification.as_mut().unwrap().states[3] = Some("present");
        assert_eq!(
            tracking(&ids, Some(&current)).unwrap().rows[0][8],
            "Présent"
        );
        current.verification.as_mut().unwrap().states[0] = Some("present");
        assert!(tracking(&ids, Some(&current)).is_err());
        current.verification.as_mut().unwrap().states.clear();
        assert!(tracking(&ids, Some(&current)).is_err());
    }
}
