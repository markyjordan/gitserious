mod terminal;

use std::io;
use std::process::ExitCode;

use gitserious_app::{
    CommitServices, ConfigurationServices, GlobalConfigurationStore, ProjectServices,
    initialize_project, resolve_global_paths,
};
use gitserious_cli::{
    Destination, Invocation, parse, write_answer, write_error, write_init_outcome,
};
use gitserious_fs::{
    GitCommitWriter, GitDraftStore, GitEditor, GitIndexWriter, GitRepositoryInitializer,
    GitRepositoryLocator, GitRepositoryStatusReader, GitWorktreePaths, SystemGlobalPathResolver,
    TomlGlobalConfigurationStore, TomlProjectStore,
};
use gitserious_tui::{Capabilities, InitialPage, RatatuiInteractiveUi};

fn main() -> ExitCode {
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let paths = match resolve_global_paths(&SystemGlobalPathResolver) {
        Ok(paths) => paths,
        Err(error) => return write_error(&mut stderr, error),
    };
    let directory = match std::env::current_dir() {
        Ok(path) => path,
        Err(error) => return write_error(&mut stderr, error),
    };
    let configuration = TomlGlobalConfigurationStore::new(paths.config().clone());
    let interactive = terminal::interactive();

    match parse(std::env::args_os(), interactive) {
        Invocation::Open(start) if !interactive => {
            write_error(&mut stderr, start.requires_terminal())
        }
        Invocation::Open(start) => {
            let page = match start {
                Destination::Home => InitialPage::Home,
                Destination::Commit => InitialPage::Commit,
                Destination::Config => InitialPage::Config,
                Destination::Help { command } => InitialPage::Help { command },
            };
            let worktree = GitWorktreePaths;
            let commit = CommitServices::new(
                &GitRepositoryLocator,
                &TomlProjectStore,
                &GitRepositoryStatusReader,
                &GitCommitWriter,
                &directory,
            )
            .citing(&worktree)
            .staging(&GitIndexWriter)
            .editing(&GitEditor)
            .drafting(&GitDraftStore);
            let config = ConfigurationServices::new(
                &GitRepositoryLocator,
                &TomlProjectStore,
                &configuration,
                &directory,
            );
            let project = ProjectServices::new(
                &GitRepositoryLocator,
                &TomlProjectStore,
                &GitRepositoryStatusReader,
                &GitRepositoryInitializer,
                &directory,
            );
            RatatuiInteractiveUi::at(page, gitserious_cli::help::catalog())
                .run(Capabilities {
                    commit: &commit,
                    config: &config,
                    project: &project,
                })
                .map_or_else(
                    |error| write_error(&mut stderr, error),
                    |()| ExitCode::SUCCESS,
                )
        }
        Invocation::Init => {
            let global = match configuration.load() {
                Ok(global) => global,
                Err(error) => return write_error(&mut stderr, error),
            };
            match initialize_project(
                &GitRepositoryLocator,
                &TomlProjectStore,
                &global,
                &directory,
            ) {
                Ok(outcome) => write_init_outcome(&mut stdout, &outcome),
                Err(error) => write_error(&mut stderr, error),
            }
        }
        Invocation::Answer(answer) => write_answer(answer, &mut stdout, &mut stderr),
    }
}
