# One module per stage of the development cycle. Run `just` to list every recipe.
# Each module sets its own working directory and shell, since modules do not
# inherit the settings in this file. Requires just 1.33.0 or newer; on a new
# checkout, run ./scripts/setup/bootstrap.sh first.

set windows-shell := ["sh", "-cu"]
set positional-arguments

mod setup 'scripts/just/setup.just'
mod check 'scripts/just/check.just'
mod verify 'scripts/just/verify.just'
mod build 'scripts/just/build.just'
mod release 'scripts/just/release.just'
mod ops 'scripts/just/ops.just'
mod tools 'scripts/just/tools.just'
mod evals 'scripts/just/evals.just'

default:
    @{{just_executable()}} --list --list-submodules

# Runs gitserious with ARGS, built with the pinned toolchain.
run *args:
    cargo xtask build run -- "$@"
