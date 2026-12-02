use gloo_net::http::Request;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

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
        return Err(format!("HTTP {} sur {path}", response.status()));
    }
    response.json::<T>().await.map_err(|e| e.to_string())
}

pub async fn post_json<B: Serialize>(path: &str, body: &B) -> Result<(), String> {
    let request = Request::post(path).json(body).map_err(|e| e.to_string())?;
    let response = request.send().await.map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!("HTTP {} sur {path}", response.status()))
    }
}

pub async fn put_json<B: Serialize>(path: &str, body: &B) -> Result<(), String> {
    let request = Request::put(path).json(body).map_err(|e| e.to_string())?;
    let response = request.send().await.map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!("HTTP {} sur {path}", response.status()))
    }
}

pub async fn delete(path: &str) -> Result<(), String> {
    let response = Request::delete(path).send().await.map_err(|e| e.to_string())?;
    if response.ok() {
        Ok(())
    } else {
        Err(format!("HTTP {} sur {path}", response.status()))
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
        return Err(format!("HTTP {} sur {path}", response.status()));
    }
    response.json::<T>().await.map_err(|e| e.to_string())
}

/// DELETE dont la réponse JSON est relue.
pub async fn delete_as<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let response = Request::delete(path).send().await.map_err(|e| e.to_string())?;
    if !response.ok() {
        return Err(format!("HTTP {} sur {path}", response.status()));
    }
    response.json::<T>().await.map_err(|e| e.to_string())
}
