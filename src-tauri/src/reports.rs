//! Exports always use the validated inventory, in the order chosen in the interface.
use crate::{actions::csv_field, app, cleanup, native, Res, SCAN};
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
                                .map(|field| field.replace(['\r', '\n', '\t'], " "))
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
#[tauri::command]
pub async fn export_list(
    ids: Vec<String>,
    format: String,
    source: String,
    columns: Vec<String>,
) -> Res<String> {
    if ids.is_empty() || ids.iter().collect::<std::collections::HashSet<_>>().len() != ids.len() {
        return Err("Sélection invalide.".into());
    }
    let report = match source.as_str() {
        "catalog" => catalog(ids, &columns)?,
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
        assert!(report().render("exe").is_err());
    }
}
