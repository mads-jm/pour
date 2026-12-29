//! Which shelves a config has, and what `pour shelf [<template>]` starts with.

use pour::config::Config;
use pour::tui::shelf_screen::{Shelf, entry, module_shelves, shelves};

use crate::{CONFIG, config};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| a.to_string()).collect()
}

fn labels(shelves: &[Shelf]) -> Vec<String> {
    shelves.iter().map(Shelf::label).collect()
}

#[test]
fn a_shelf_is_a_template_and_a_folder() {
    let found = shelves(&config());
    // `bean`: three fields, two folders, `Beans` and `Beans/` being one.
    // `tea`: one field. `unused` and `grinder`: none.
    let pairs: Vec<(&str, &str)> = found
        .iter()
        .map(|s| (s.template.as_str(), s.source.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [("bean", "Beans"), ("bean", "Gifts"), ("tea", "Teas")]
    );
    assert_eq!(found[0].spellings, ["Beans", "Beans/"]);
    assert_eq!(found[1].spellings, ["Gifts"]);
}

#[test]
fn a_template_with_several_shelves_is_labelled_with_the_folder() {
    assert_eq!(
        labels(&shelves(&config())),
        ["bean · Beans", "bean · Gifts", "tea"]
    );
}

#[test]
fn backslashes_and_trailing_slashes_name_the_same_folder() {
    let toml = CONFIG
        .replace("source = \"Beans/\"", "source = 'Beans\\'")
        .replace("source = \"Gifts\"", "source = \"Beans//\"");
    let found = shelves(&Config::from_toml(&toml).unwrap());
    let bean: Vec<&Shelf> = found.iter().filter(|s| s.template == "bean").collect();
    assert_eq!(bean.len(), 1, "{found:?}");
    assert_eq!(bean[0].source, "Beans");
    assert_eq!(bean[0].spellings, ["Beans", "Beans//", "Beans\\"]);
    assert_eq!(bean[0].label(), "bean");
}

#[test]
fn a_modules_shelves_are_the_ones_its_fields_are_on() {
    // `brew`: `bean` from `Beans` and `Gifts`, and `grinder`, which has no
    // archive table. `cupping`: `bean` from `Beans/`, and `tea`.
    assert_eq!(
        labels(&module_shelves(&config(), "brew")),
        ["bean · Beans", "bean · Gifts"]
    );
    assert_eq!(
        labels(&module_shelves(&config(), "cupping")),
        ["bean · Beans", "tea"]
    );
    assert_eq!(module_shelves(&config(), "nope"), []);
}

#[test]
fn a_modules_shelves_are_taken_from_shelves_unchanged() {
    // Spellings from every module, and the label `shelves` gives.
    let all = shelves(&config());
    let cupping = module_shelves(&config(), "cupping");
    assert_eq!(cupping, [all[0].clone(), all[2].clone()]);
    assert_eq!(cupping[0].spellings, ["Beans", "Beans/"]);
}

#[test]
fn two_spellings_of_one_folder_put_a_module_on_one_shelf() {
    let toml = CONFIG.replace("source = \"Gifts\"", "source = \"Beans/\"");
    let brew = module_shelves(&Config::from_toml(&toml).unwrap(), "brew");
    assert_eq!(labels(&brew), ["bean"]);
    assert_eq!(brew[0].spellings, ["Beans", "Beans/"]);
}

#[test]
fn no_argument_starts_with_every_shelf() {
    assert_eq!(entry(&config(), &[]).unwrap(), shelves(&config()));
}

#[test]
fn a_template_argument_narrows_to_its_shelves() {
    assert_eq!(
        labels(&entry(&config(), &args(&["bean"])).unwrap()),
        ["bean · Beans", "bean · Gifts"]
    );
    assert_eq!(labels(&entry(&config(), &args(&["tea"])).unwrap()), ["tea"]);
}

#[test]
fn a_name_with_no_shelf_is_refused_with_the_templates_that_have_one() {
    // Not a template, a template with no archive table, and one with a table
    // that no field names.
    for name in ["nope", "grinder", "unused"] {
        let error = entry(&config(), &args(&[name])).unwrap_err();
        assert!(error.contains(&format!("'{name}'")), "{error}");
        assert!(
            error.contains("templates with a shelf: bean, tea"),
            "{error}"
        );
    }
}

#[test]
fn a_second_argument_is_refused_with_a_pointer_to_help() {
    let error = entry(&config(), &args(&["bean", "extra"])).unwrap_err();
    assert!(error.contains("'extra'"), "{error}");
    assert!(error.contains("pour --help"), "{error}");
}

#[test]
fn a_flag_is_refused_as_a_flag_not_a_template() {
    for flag in ["--help", "-h"] {
        let error = entry(&config(), &args(&[flag])).unwrap_err();
        assert_eq!(
            error,
            format!("unknown flag '{flag}'\nrun 'pour --help' for usage")
        );
    }
}

#[test]
fn a_config_with_no_shelf_is_refused() {
    // `bean`'s fields gone: its table is there, but no field names it.
    let toml = CONFIG
        .replace("allow_create = true\ncreate_template = \"bean\"", "")
        .replace("allow_create = true\ncreate_template = \"tea\"", "");
    let config = Config::from_toml(&toml).unwrap();
    assert!(shelves(&config).is_empty());
    let error = entry(&config, &[]).unwrap_err();
    assert!(
        error.contains("no template with an archive table is named by"),
        "{error}"
    );
}
