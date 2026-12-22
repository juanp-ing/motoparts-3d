//! Motor de búsqueda instantánea en memoria y priorización por motocicleta.
//!
//! Normalizamos tildes, mayúsculas y guiones para que en mostrador baste escribir
//! fragmentos rápidos como `"pf102"` o `"bujia boxer"`.

use crate::domain::Part;

/// Clasificación de relevancia respecto a la motocicleta buscada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchTier {
    /// Coincidencia directa por pieza, código o moto original/principal.
    OriginalMoto,
    /// Coincidencia alcanzada únicamente gracias a una moto compatible secundaria.
    CompatibleMoto,
}

/// Resultado mínimo de búsqueda: identificador del repuesto y su prioridad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchHit {
    pub part_id: i64,
    pub tier: MatchTier,
}

/// Normaliza un texto a minúsculas sin tildes y con puntuación convertida en espacios simples.
pub fn normalize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;

    for ch in input.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => ' ',
        };

        if mapped == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }

    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn compact_alnum(normalized: &str) -> String {
    normalized.chars().filter(|c| *c != ' ').collect()
}

/// Busca repuestos y los ordena primero por `MatchTier::OriginalMoto` y luego `CompatibleMoto`.
pub fn search_parts(parts: &[Part], query: &str) -> Vec<SearchHit> {
    let normalized_query = normalize_text(query);
    let tokens: Vec<&str> = normalized_query.split_whitespace().collect();

    if tokens.is_empty() {
        let mut sorted: Vec<(&Part, String)> =
            parts.iter().map(|p| (p, normalize_text(&p.name))).collect();
        sorted.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.id.cmp(&b.0.id)));
        return sorted
            .into_iter()
            .map(|(p, _)| SearchHit {
                part_id: p.id,
                tier: MatchTier::OriginalMoto,
            })
            .collect();
    }

    struct RankedHit {
        hit: SearchHit,
        name_or_ref_matches: usize,
        normalized_name: String,
    }

    let mut ranked = Vec::new();

    for part in parts {
        let name = normalize_text(&part.name);
        let brand_ref = normalize_text(&part.brand_ref);
        let brand_ref_compact = compact_alnum(&brand_ref);
        let original_moto = normalize_text(&part.original_moto);
        let compatible_motos: Vec<String> = part
            .compatible_motos
            .iter()
            .map(|m| normalize_text(m))
            .collect();

        let mut all_match = true;
        let mut used_compatible_only = false;
        let mut name_or_ref_matches = 0usize;

        for token in &tokens {
            let in_name = name.contains(token);
            let in_ref = brand_ref.contains(token) || brand_ref_compact.contains(token);
            let in_primary_moto = original_moto.contains(token);

            if in_name || in_ref {
                name_or_ref_matches += 1;
            }

            if in_name || in_ref || in_primary_moto {
                continue;
            }

            let in_compatible = compatible_motos.iter().any(|m| m.contains(token));
            if in_compatible {
                used_compatible_only = true;
            } else {
                all_match = false;
                break;
            }
        }

        if all_match {
            let tier = if used_compatible_only {
                MatchTier::CompatibleMoto
            } else {
                MatchTier::OriginalMoto
            };
            ranked.push(RankedHit {
                hit: SearchHit {
                    part_id: part.id,
                    tier,
                },
                name_or_ref_matches,
                normalized_name: name,
            });
        }
    }

    ranked.sort_by(|a, b| {
        a.hit
            .tier
            .cmp(&b.hit.tier)
            .then_with(|| b.name_or_ref_matches.cmp(&a.name_or_ref_matches))
            .then_with(|| a.normalized_name.cmp(&b.normalized_name))
            .then_with(|| a.hit.part_id.cmp(&b.hit.part_id))
    });

    ranked.into_iter().map(|r| r.hit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_part(
        id: i64,
        name: &str,
        brand_ref: &str,
        original_moto: &str,
        compatibles: &[&str],
    ) -> Part {
        Part {
            id,
            name: name.into(),
            brand_ref: brand_ref.into(),
            price: 20_000,
            original_moto: original_moto.into(),
            compatible_motos: compatibles.iter().map(|s| (*s).to_string()).collect(),
            drawer_node: Some("cajon_estante1_a1".into()),
            model_rel_path: None,
        }
    }

    #[test]
    fn prioritizes_original_moto_above_compatible_moto() {
        let parts = vec![
            sample_part(
                1,
                "Pastillas freno",
                "PF-102",
                "Boxer CT 100",
                &["Platino 100", "Discover 100"],
            ),
            sample_part(
                2,
                "Pastillas freno",
                "PF-210",
                "Platino 100",
                &["Boxer CT 100"],
            ),
        ];
        let hits = search_parts(&parts, "pastilla platino");
        assert_eq!(
            hits,
            vec![
                SearchHit {
                    part_id: 2,
                    tier: MatchTier::OriginalMoto
                },
                SearchHit {
                    part_id: 1,
                    tier: MatchTier::CompatibleMoto
                },
            ]
        );
    }

    #[test]
    fn matches_ignoring_accents_case_and_reference_hyphens() {
        let parts = vec![sample_part(
            10,
            "Bujía Iridium",
            "NGK-CR8EIX",
            "Pulsar NS 200",
            &["Dominar 250"],
        )];
        assert_eq!(search_parts(&parts, "bujia pulsar")[0].part_id, 10);
        assert_eq!(search_parts(&parts, "ngk cr8eix")[0].part_id, 10);
        assert_eq!(search_parts(&parts, "ngkcr8eix")[0].part_id, 10);
        assert_eq!(search_parts(&parts, "PF-102").len(), 0);
    }

    #[test]
    fn empty_query_returns_all_parts_alphabetically_as_original_tier() {
        let parts = vec![
            sample_part(1, "Kit de arrastre", "", "NKD 125", &[]),
            sample_part(2, "Bujía estándar", "", "Boxer CT 100", &[]),
        ];
        let hits = search_parts(&parts, "   ");
        assert_eq!(
            hits.iter().map(|h| h.part_id).collect::<Vec<_>>(),
            vec![2, 1]
        );
        assert!(hits.iter().all(|h| h.tier == MatchTier::OriginalMoto));
    }

    #[test]
    fn normalize_text_strips_accents_and_collapses_punctuation() {
        assert_eq!(
            normalize_text("Bujía Ñoño PF-102 / Pro"),
            "bujia nono pf 102 pro"
        );
    }
}
