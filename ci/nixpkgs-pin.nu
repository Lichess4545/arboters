#!/usr/bin/env nu

const INPUTS = [nixpkgs rust-overlay]

def pinned [lock: string, input: string]: nothing -> string {
  let nodes = open --raw $lock | from json | get nodes
  $nodes | get ($nodes.root.inputs | get $input) | get locked.rev
}

def mismatches []: nothing -> list<string> {
  $INPUTS | each {|input|
    let flake = pinned flake.lock $input
    let devenv = pinned devenv.lock $input
    if $flake != $devenv { $"($input) pins differ: flake.lock ($flake), devenv.lock ($devenv)" }
  } | compact
}

def main [] {
  cd (git rev-parse --show-toplevel)
  let differences = mismatches
  if ($differences | is-empty) { return }
  $differences | each {|line| print --stderr $line }
  print --stderr "Run: nix flake update nixpkgs rust-overlay, then devenv update nixpkgs rust-overlay, until both match."
  exit 1
}
