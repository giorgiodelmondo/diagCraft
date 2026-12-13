// build.rhai — entry point of the built-in library sources:
//   ldlib generate libs/_src libs
// writes libs/<library>/library.json and libs/<library>/<category>.json. The parametric generators
// (libs/<library>/generators.rhai) are hand-written and used at run time.
#{
    libraries: [
        include("electronics"),
        include("electrical"),
        include("rf"),
        include("network"),
        include("instruments"),
    ],
}
