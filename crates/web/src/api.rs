use gloo_net::http::{Request, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Message d'erreur lisible : le texte du serveur quand il y en a un
/// (« Dossier introuvable : … »), sinon « HTTP 400 sur /api/… ».
async fn failure(response: Response, path: &str) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let body = body.trim();
    let short: String = body.chars().take(160).collect();
    if short.is_empty() || short.starts_with('{') || short.starts_with('<') {
        format!("HTTP {status} sur {path}")
    } else {
        format!("{short} (HTTP {status})")
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Health {
    /// `None` si le serveur ne renseigne pas encore ce champ.
    #[serde(default)]
    pub storage: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct BrowseEntry {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct BrowseListing {
    pub path: String,
    pub parent: Option<String>,
    pub dirs: Vec<BrowseEntry>,
    pub roots: Vec<BrowseEntry>,
}

pub async fn get<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let response = Request::get(path).send().await.map_err(|e| e.to_string())?;
    if !response.ok() {
        return Err(failure(response, path).await);
    }
    response.json::<T>().await.map_err(|e| e.to_string())
}

pub async fn post_json<B: Serialize>(path: &str, body: &B) -> Result<(), String> {
    let request = Request::post(path).json(body).map_err(|e| e.to_string())?;
    let response = request.send().await.map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(failure(response, path).await)
    }
}

pub async fn put_json<B: Serialize>(path: &str, body: &B) -> Result<(), String> {
    let request = Request::put(path).json(body).map_err(|e| e.to_string())?;
    let response = request.send().await.map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(failure(response, path).await)
    }
}

pub async fn delete(path: &str) -> Result<(), String> {
    let response = Request::delete(path).send().await.map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(failure(response, path).await)
    }
}

/// POST dont la réponse JSON est relue (ex. réglages après ajout d'un dossier).
pub async fn post_json_as<B: Serialize, T: DeserializeOwned>(
    path: &str,
    body: &B,
) -> Result<T, String> {
    let request = Request::post(path).json(body).map_err(|e| e.to_string())?;
    let response = request.send().await.map_err(|e| e.to_string())?;
    if !response.ok() {
        return Err(failure(response, path).await);
    }
    response.json::<T>().await.map_err(|e| e.to_string())
}

/// DELETE dont la réponse JSON est relue.
pub async fn delete_as<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let response = Request::delete(path).send().await.map_err(|e| e.to_string())?;
    if !response.ok() {
        return Err(failure(response, path).await);
    }
    response.json::<T>().await.map_err(|e| e.to_string())
}
