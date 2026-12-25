//! Ready-made requests a person can start their agent with. Agent programs list them for the person: Claude Code as
//! `/mcp__dnacalc__join` and so on. docs/user/agents.md names each of them.
use serde_json::{Value, json};

struct Prompt {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    /// What the person may add, when the prompt takes something.
    goal: Option<&'static str>,
    text: &'static str,
}

const PROMPTS: [Prompt; 5] = [
    Prompt {
        name: "join", title: "Work with me in this workbook", goal: None,
        description: "Look at the workbook, then listen to me in its chat until I say we are done.",
        text: "Work with me in the workbook I have open in DNA Calc. Look at it, tell me in one or two sentences in its chat what you \
see, and then wait for my messages there. Go on listening after each answer until I say that we are done. Put changes in front of me \
as small proposals, one idea each.",
    },
    Prompt {
        name: "explain", title: "Explain this workbook", goal: None,
        description: "What the workbook does, which cells are inputs, and how the results come about.",
        text: "Explain the workbook I have open in DNA Calc to somebody who has never seen it: what it is for, which cells are inputs, \
which are results, and how the results come about. Name the cells. If it has macros, say what each one does. Change nothing.",
    },
    Prompt {
        name: "check", title: "Look for mistakes", goal: None,
        description: "Look for formulas that break their pattern, fixed numbers in formulas, errors and doubtful ranges.",
        text: "Look for mistakes in the workbook I have open in DNA Calc: errors, a formula that differs from its neighbours, a number \
typed over a formula, a range that stops too early, a rate written inside a formula. Say for each what you saw, in which cell, and why \
it matters. Propose a repair only where you are sure.",
    },
    Prompt {
        name: "macro", title: "Work on a macro",
        goal: Some("What the macro should do, or what you want to know about one."),
        description: "Write, explain or repair VBA of this workbook.",
        text: "Help me with the VBA of the workbook I have open in DNA Calc. Read the modules it has with read_macros and the cells the \
code uses with read_cells before you write anything. You cannot change or run code through this connection: show me each whole procedure \
and say which module it belongs in. If you have the vbacli tool, check the code with it first, on a copy of the file. How to get it, and how to run a macro on a copy, is at \
https://dnacalc.com/help/agents/index.md under Macros.",
    },
    Prompt {
        name: "view", title: "Make a view for this workbook",
        goal: Some("What the view should show, and for whom."),
        description: "Write a view file for DNA Calc that I can import.",
        text: "Make a view for the workbook I have open in DNA Calc. A view is one JSON file; it changes how the workbook looks and never \
what it calculates. Look at the workbook first, then read the part about views at https://dnacalc.com/help/agents/index.md and follow it: \
start from an example, check the file with dnacalc skin validate, and tell me where you saved it and how to import it.",
    },
];

pub(super) fn list() -> Value {
    PROMPTS.iter().map(|prompt| {
        let mut one = json!({ "name": prompt.name, "title": prompt.title, "description": prompt.description });
        if let Some(goal) = prompt.goal {
            one["arguments"] = json!([{ "name": "goal", "description": goal, "required": false }]);
        }
        one
    }).collect()
}

pub(super) fn get(name: &str, arguments: &Value) -> Option<Value> {
    let prompt = PROMPTS.iter().find(|prompt| prompt.name == name)?;
    let goal = arguments["goal"].as_str().map(str::trim).filter(|goal| prompt.goal.is_some() && !goal.is_empty());
    let text = goal.map_or_else(|| prompt.text.to_owned(), |goal| format!("{}\n\nWhat I want: {goal}", prompt.text));
    Some(json!({
        "description": prompt.description,
        "messages": [{ "role": "user", "content": { "type": "text", "text": text } }],
    }))
}
