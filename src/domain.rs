//! Tipos centrales del dominio, validación de repuestos y formato de precios.
//!
//! En Rust usamos `enum` y `struct` fuertes para impedir estados inválidos desde
//! compilación. Los errores se modelan con `thiserror` en lugar de excepciones.

use glam::Vec3;
use thiserror::Error;

/// Errores de validación y formato en los datos del catálogo.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    #[error("El nombre del repuesto no puede estar vacío")]
    EmptyPartName,
    #[error("La moto original no puede estar vacía")]
    EmptyOriginalMoto,
    #[error("El precio no puede ser negativo")]
    NegativePrice,
    #[error("Precio inválido: '{0}'")]
    InvalidPriceFormat(String),
    #[error("Eje de deslizamiento desconocido: '{0}'")]
    InvalidSlideAxis(String),
}

/// Dirección local en la que se abre o desliza un cajón al resaltarse en 3D.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SlideAxis {
    PosX,
    NegX,
    PosY,
    NegY,
    #[default]
    PosZ,
    NegZ,
    None,
}

impl SlideAxis {
    /// Lista ordenada de todos los ejes disponibles para mostrar en selectores de interfaz.
    pub const ALL: [SlideAxis; 7] = [
        SlideAxis::PosX,
        SlideAxis::NegX,
        SlideAxis::PosY,
        SlideAxis::NegY,
        SlideAxis::PosZ,
        SlideAxis::NegZ,
        SlideAxis::None,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            SlideAxis::PosX => "+X",
            SlideAxis::NegX => "-X",
            SlideAxis::PosY => "+Y",
            SlideAxis::NegY => "-Y",
            SlideAxis::PosZ => "+Z",
            SlideAxis::NegZ => "-Z",
            SlideAxis::None => "NONE",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            SlideAxis::PosX => "+X (Derecha)",
            SlideAxis::NegX => "-X (Izquierda)",
            SlideAxis::PosY => "+Y (Arriba)",
            SlideAxis::NegY => "-Y (Abajo)",
            SlideAxis::PosZ => "+Z (Frente)",
            SlideAxis::NegZ => "-Z (Atrás)",
            SlideAxis::None => "Sin deslizar",
        }
    }

    pub fn parse(s: &str) -> Result<Self, DomainError> {
        match s.trim().to_ascii_uppercase().as_str() {
            "+X" => Ok(SlideAxis::PosX),
            "-X" => Ok(SlideAxis::NegX),
            "+Y" => Ok(SlideAxis::PosY),
            "-Y" => Ok(SlideAxis::NegY),
            "+Z" => Ok(SlideAxis::PosZ),
            "-Z" => Ok(SlideAxis::NegZ),
            "NONE" => Ok(SlideAxis::None),
            other => Err(DomainError::InvalidSlideAxis(other.to_string())),
        }
    }

    pub fn unit_vec(self) -> Vec3 {
        match self {
            SlideAxis::PosX => Vec3::X,
            SlideAxis::NegX => Vec3::NEG_X,
            SlideAxis::PosY => Vec3::Y,
            SlideAxis::NegY => Vec3::NEG_Y,
            SlideAxis::PosZ => Vec3::Z,
            SlideAxis::NegZ => Vec3::NEG_Z,
            SlideAxis::None => Vec3::ZERO,
        }
    }
}

/// Configuración persistida de cada objeto/cajón presente en `local.glb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawerConfig {
    pub node_name: String,
    pub display_label: String,
    pub slide_axis: SlideAxis,
    pub is_enabled: bool,
    pub is_present: bool,
}

/// Repuesto ya guardado en SQLite (con identificador único `id`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub id: i64,
    pub name: String,
    pub brand_ref: String,
    pub price: i64,
    pub original_moto: String,
    pub compatible_motos: Vec<String>,
    pub drawer_node: Option<String>,
    pub model_rel_path: Option<String>,
}

/// Borrador para crear o actualizar un repuesto antes de validarlo y guardarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartDraft {
    pub name: String,
    pub brand_ref: String,
    pub price: i64,
    pub original_moto: String,
    pub compatible_motos: Vec<String>,
    pub drawer_node: Option<String>,
    pub model_rel_path: Option<String>,
}

impl PartDraft {
    /// Limpia espacios, valida campos obligatorios y deduplica las motos compatibles.
    pub fn validate(self) -> Result<PartDraft, DomainError> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err(DomainError::EmptyPartName);
        }

        let original_moto = self.original_moto.trim().to_string();
        if original_moto.is_empty() {
            return Err(DomainError::EmptyOriginalMoto);
        }

        if self.price < 0 {
            return Err(DomainError::NegativePrice);
        }

        let original_lower = original_moto.to_lowercase();
        let mut seen = std::collections::HashSet::new();
        seen.insert(original_lower);

        let mut compatible_motos = Vec::new();
        for raw_moto in self.compatible_motos {
            let trimmed = raw_moto.trim();
            if trimmed.is_empty() {
                continue;
            }
            if seen.insert(trimmed.to_lowercase()) {
                compatible_motos.push(trimmed.to_string());
            }
        }

        let drawer_node = self
            .drawer_node
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());

        let model_rel_path = self
            .model_rel_path
            .map(|p| p.trim().replace('\\', "/"))
            .filter(|p| !p.is_empty());

        Ok(PartDraft {
            name,
            brand_ref: self.brand_ref.trim().to_string(),
            price: self.price,
            original_moto,
            compatible_motos,
            drawer_node,
            model_rel_path,
        })
    }
}

/// Formatea un precio entero en pesos con separador de miles por punto (ej. `28000` -> `"$ 28.000"`).
pub fn format_price(price: i64) -> String {
    let is_negative = price < 0;
    let digits = price.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);

    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(ch);
    }

    let formatted: String = grouped.chars().rev().collect();
    if is_negative {
        format!("-$ {formatted}")
    } else {
        format!("$ {formatted}")
    }
}

/// Convierte una entrada rápida de mostrador (`"$ 28.000"`, `"28,000"`, `"28000"`) en entero `i64`.
pub fn parse_price_input(raw: &str) -> Result<i64, DomainError> {
    let trimmed = raw.trim();
    let without_symbol = trimmed.strip_prefix('$').unwrap_or(trimmed).trim();

    if without_symbol.is_empty() || without_symbol.starts_with('-') {
        return Err(DomainError::InvalidPriceFormat(raw.to_string()));
    }

    let mut digits = String::with_capacity(without_symbol.len());
    for ch in without_symbol.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if ch == '.' || ch == ',' || ch.is_whitespace() {
            continue;
        } else {
            return Err(DomainError::InvalidPriceFormat(raw.to_string()));
        }
    }

    if digits.is_empty() {
        return Err(DomainError::InvalidPriceFormat(raw.to_string()));
    }

    digits
        .parse::<i64>()
        .map_err(|_| DomainError::InvalidPriceFormat(raw.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_cop_integer_prices_with_dot_thousands() {
        assert_eq!(format_price(0), "$ 0");
        assert_eq!(format_price(850), "$ 850");
        assert_eq!(format_price(28_000), "$ 28.000");
        assert_eq!(format_price(1_250_000), "$ 1.250.000");
    }

    #[test]
    fn formats_negative_prices_defensively() {
        assert_eq!(format_price(-12_500), "-$ 12.500");
    }

    #[test]
    fn parses_quick_price_inputs_with_currency_and_separators() {
        assert_eq!(parse_price_input("28000").unwrap(), 28_000);
        assert_eq!(parse_price_input("$ 28.000").unwrap(), 28_000);
        assert_eq!(parse_price_input("28,000").unwrap(), 28_000);
        assert!(parse_price_input("").is_err());
        assert!(parse_price_input("-500").is_err());
        assert!(parse_price_input("28abc").is_err());
        assert!(parse_price_input("99999999999999999999999").is_err());
    }

    #[test]
    fn part_draft_validation_trims_deduplicates_and_removes_original_moto_from_compatibles() {
        let draft = PartDraft {
            name: "  Pastillas freno del. ".into(),
            brand_ref: " PF-102 ".into(),
            price: 28_000,
            original_moto: "Boxer CT 100".into(),
            compatible_motos: vec![
                "Platino 100".into(),
                "boxer ct 100".into(),
                " platino 100 ".into(),
                "".into(),
            ],
            drawer_node: Some("cajon_a1".into()),
            model_rel_path: None,
        };
        let clean = draft.validate().unwrap();
        assert_eq!(clean.name, "Pastillas freno del.");
        assert_eq!(clean.brand_ref, "PF-102");
        assert_eq!(clean.original_moto, "Boxer CT 100");
        assert_eq!(clean.compatible_motos, vec!["Platino 100"]);
    }

    #[test]
    fn part_draft_validation_rejects_empty_required_fields_and_negative_price() {
        let base = PartDraft {
            name: "Bujía".into(),
            brand_ref: String::new(),
            price: 10_000,
            original_moto: "NKD 125".into(),
            compatible_motos: vec![],
            drawer_node: None,
            model_rel_path: None,
        };
        assert_eq!(
            PartDraft {
                name: "   ".into(),
                ..base.clone()
            }
            .validate(),
            Err(DomainError::EmptyPartName)
        );
        assert_eq!(
            PartDraft {
                original_moto: "".into(),
                ..base.clone()
            }
            .validate(),
            Err(DomainError::EmptyOriginalMoto)
        );
        assert_eq!(
            PartDraft { price: -1, ..base }.validate(),
            Err(DomainError::NegativePrice)
        );
    }

    #[test]
    fn slide_axis_roundtrips_strings_and_unit_vectors() {
        for axis in [
            SlideAxis::PosX,
            SlideAxis::NegX,
            SlideAxis::PosY,
            SlideAxis::NegY,
            SlideAxis::PosZ,
            SlideAxis::NegZ,
            SlideAxis::None,
        ] {
            assert_eq!(SlideAxis::parse(axis.as_str()).unwrap(), axis);
        }
        assert_eq!(SlideAxis::PosZ.unit_vec(), Vec3::Z);
        assert_eq!(SlideAxis::None.unit_vec(), Vec3::ZERO);
        assert!(SlideAxis::parse("INVALID").is_err());
    }
}
