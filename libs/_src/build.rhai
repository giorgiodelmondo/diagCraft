// build.rhai — entry point of the built-in library sources:
//   ldlib generate libs/_src libs
// writes libs/<library>/library.json and libs/<library>/<category>.json. The parametric generators
// (libs/<library>/generators.rhai) are hand-written and used at run time. uml, statemachine, bpmn,
// orgchart, floorplan, timeline and general are shape libraries: their symbols are master shapes (shapes.rhai).
#{
    libraries: [
        include("electronics"),
        include("electrical"),
        include("rf"),
        include("network"),
        include("instruments"),
        include("uml"),
        include("statemachine"),
        include("bpmn"),
        include("orgchart"),
        include("floorplan"),
        include("timeline"),
        include("general"),
    ],
}
