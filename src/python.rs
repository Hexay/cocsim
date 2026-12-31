//! The Python extension module `cocsim._native`, used through the package in python/cocsim/.
use crate::api::{Options, Tables, guarded};
use crate::session::{Action, FIELDS, Session};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use serde_json::Value;
use std::sync::{Mutex, MutexGuard};

fn parse(text: &str) -> PyResult<Value> {
    serde_json::from_str(text).map_err(|e| PyValueError::new_err(e.to_string()))
}

/// The game tables of one content version. `run` releases the GIL, so threads run battles in parallel.
#[pyclass(name = "Tables", frozen)]
struct PyTables(Tables);

#[pymethods]
impl PyTables {
    #[new]
    fn new(tables_json: &str) -> PyResult<Self> {
        Ok(PyTables(Tables::new(&parse(tables_json)?)))
    }

    /// The result JSON of the battle `input_json` describes.
    #[pyo3(signature = (input_json, end=None, trace=false, digest=false))]
    fn run(&self, py: Python<'_>, input_json: &str, end: Option<u32>, trace: bool, digest: bool) -> PyResult<String> {
        let input = parse(input_json)?;
        py.detach(|| self.0.run(&input, Options { end, trace, digest }))
            .map(|v| v.to_string())
            .map_err(PyRuntimeError::new_err)
    }

    /// The battle `input_json` describes, before its first sub-step.
    #[pyo3(signature = (input_json, digest=false))]
    fn start(&self, py: Python<'_>, input_json: &str, digest: bool) -> PyResult<PySession> {
        let input = parse(input_json)?;
        py.detach(|| guarded(|| Session::new(&self.0, &input, digest))).map(PySession::new).map_err(PyRuntimeError::new_err)
    }
}

/// One interactive battle (session.rs). After an error it only repeats that error.
#[pyclass(name = "Session", frozen)]
struct PySession(Mutex<Result<Session, String>>);

impl PySession {
    fn new(s: Session) -> Self {
        PySession(Mutex::new(Ok(s)))
    }

    fn lock(&self) -> MutexGuard<'_, Result<Session, String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `f` on the battle without the GIL.
    fn with<T: Send>(&self, py: Python<'_>, f: impl FnOnce(&mut Session) -> Result<T, String> + Send) -> PyResult<T> {
        py.detach(|| {
            let mut held = self.lock();
            let out = match &mut *held {
                Ok(s) => guarded(|| f(s)),
                Err(why) => return Err(why.clone()),
            };
            if let Err(why) = &out {
                *held = Err(why.clone());
            }
            out
        }).map_err(PyRuntimeError::new_err)
    }
}

#[pymethods]
impl PySession {
    /// None, or why the game refuses it. `kind`: deploy, spell, hero, ability, redeploy or surrender; x, y in 1/512 tile.
    #[pyo3(signature = (kind, data=0, x=0, y=0, castle=false))]
    fn act(&self, py: Python<'_>, kind: &str, data: u32, x: i32, y: i32, castle: bool) -> PyResult<Option<&'static str>> {
        let action = match kind {
            "deploy" => Action::Deploy { unit: data, x, y, castle },
            "spell" => Action::Spell { spell: data, x, y, castle },
            "hero" => Action::Hero { hero: data, x, y },
            "ability" => Action::Ability { data },
            "redeploy" => Action::Redeploy { list: data, x, y, castle },
            "surrender" => Action::Surrender,
            _ => return Err(PyValueError::new_err(format!("no action {kind}"))),
        };
        self.with(py, |s| Ok(s.act(action).err()))
    }

    fn step(&self, py: Python<'_>, n: u32) -> PyResult<u32> {
        self.with(py, |s| s.step(n))
    }

    #[pyo3(signature = (reveal_all=false))]
    fn observe(&self, py: Python<'_>, reveal_all: bool) -> PyResult<String> {
        self.with(py, |s| Ok(s.observe(reveal_all).to_string()))
    }

    fn shots(&self, py: Python<'_>) -> PyResult<String> {
        self.with(py, |s| Ok(s.shots().to_string()))
    }

    fn summary(&self, py: Python<'_>) -> PyResult<String> {
        self.with(py, |s| Ok(s.summary().to_string()))
    }

    fn fork(&self, py: Python<'_>) -> PyResult<PySession> {
        self.with(py, |s| Ok(s.clone())).map(PySession::new)
    }
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("FIELDS", FIELDS.map(|(k, v)| (k, v.to_vec())).to_vec())?;
    m.add_class::<PyTables>()?;
    m.add_class::<PySession>()
}
