# One module per stage of the development cycle. Run `just` to list every recipe.
# Each module sets its own working directory and shell, since modules do not
# inherit the settings in this file. Requires just 1.33.0 or newer; on a new
# checkout, run ./scripts/setup/bootstrap.sh first.

set windows-shell := ["sh", "-cu"]
set positional-arguments

mod setup 'just/setup.just'
mod check 'just/check.just'
mod build 'just/build.just'
mod release 'just/release.just'
mod ops 'just/ops.just'
mod evals 'just/evals.just'

default:
    @{{just_executable()}} --list --list-submodules

# Runs gitserious with ARGS, built with the pinned toolchain.
run *args:
    cargo xtask build run -- "$@"
