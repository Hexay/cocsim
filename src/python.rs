//! The Python extension module `cocsim._native`, used through the package in python/cocsim/.
use crate::api::{Options, Tables};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use serde_json::Value;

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
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyTables>()
}
