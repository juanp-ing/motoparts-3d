# Política de Seguridad

## Arquitectura Local y Privacidad de Datos

**MotoParts 3D** es una aplicación 100 % local y sin telemetría:
- No abre puertos de red ni realiza peticiones HTTP externas.
- La base de datos comercial (`data/catalogo.db`) y los modelos particulares del establecimiento (`data/modelos/`) están excluidos del control de versiones mediante `.gitignore` y nunca deben subirse al repositorio.

## Reporte de Vulnerabilidades

Si identificas un problema de seguridad (por ejemplo, corrupción de memoria al parsear archivos `.glb` malformados o inyección en consultas locales), repórtalo de forma privada a través de la pestaña **Security -> Report a vulnerability** del repositorio en GitHub o contactando directamente a **Juan Pablo Puentes Candanoza (`@juanp-ing`)**, evitando publicar archivos de explotación en Issues públicos.
