//! Which shelves a config has, and what `pour shelf [<template>]` starts with.

use pour::config::Config;
use pour::tui::shelf_screen::{Shelf, entry, shelves};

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
