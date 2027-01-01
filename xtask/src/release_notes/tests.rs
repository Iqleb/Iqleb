use super::*;

mod body;
mod changelog;
mod dates;
mod fragments;
mod library;
mod run;

fn fragment(id: &str, category: &str, description: &str) -> Fragment {
    Fragment {
        id: id.to_string(),
        category: category.to_string(),
        description: description.to_string(),
        library: false,
    }
}

fn library_fragment(id: &str, category: &str, description: &str) -> Fragment {
    Fragment {
        library: true,
        ..fragment(id, category, description)
    }
}

fn write(dir: &Path, name: &str, contents: &str) {
    std::fs::write(dir.join(name), contents).unwrap();
}
