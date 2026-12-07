-- replicas/<anfitrión>-<space_id>.sqlite — migración 2 (esquema v1.2, set I de la fase 0, 2026-11-28)
-- La réplica se puede borrar y reconstruir; aun así se migra para no obligar a descargar la lista
-- otra vez. Ver MODELO-DATOS.md, sección 5.

PRAGMA user_version = 2;

-- Quién la comparte (D-65): una réplica es de (anfitrión, space_id). NULL en réplicas anteriores:
-- la app lo rellena con el anfitrión de remote_spaces al abrirla.
ALTER TABLE meta ADD COLUMN host_device_id BLOB
  CHECK (host_device_id IS NULL OR length(host_device_id) = 32);

-- Estado de la huella del catálogo calculada sobre la réplica (P-2, PROTOCOLO 5.3.2).
-- NULL = no calculado (réplica perezosa, o anterior a esta versión).
ALTER TABLE meta ADD COLUMN catalog_lthash BLOB
  CHECK (catalog_lthash IS NULL OR length(catalog_lthash) = 2048);
