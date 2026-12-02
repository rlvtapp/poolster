use super::*;

pub(crate) fn poolster_sdk_client(
    api: &Api,
    class_name: &str,
    group_by_tag: bool,
    style: SdkClientStyle,
    root: &str,
    runtime_dir: &str,
) -> Result<Vec<GeneratedFile>> {
    match style {
        SdkClientStyle::Flat => Ok(vec![GeneratedFile::new(
            format!("{root}/client.ts"),
            poolster_flat_sdk_client(api, class_name, group_by_tag, runtime_dir),
        )?]),
        SdkClientStyle::Namespaced => {
            poolster_namespaced_sdk_client(api, class_name, group_by_tag, root, runtime_dir)
        }
    }
}

pub(crate) fn poolster_flat_sdk_client(
    api: &Api,
    class_name: &str,
    group_by_tag: bool,
    runtime_dir: &str,
) -> String {
    let mut output = String::from(&format!(
        "import type {{ ClientConfig, ClientInstance }} from './{runtime_dir}/client'\nimport {{ createClient }} from './{runtime_dir}/client'\n"
    ));
    for operation in &api.operations {
        let function = lower_camel_identifier(&operation.id);
        let module = operation_file_identifier(&operation.id);
        let group = if group_by_tag {
            operation_tag_directory(operation)
        } else {
            String::new()
        };
        let path = if group.is_empty() {
            format!("./clients/{module}")
        } else {
            format!("./clients/{group}/{module}")
        };
        output.push_str(&format!("import {{ {function} }} from '{path}'\n"));
    }
    if has_pagination(api) {
        output.push_str(pagination_helpers());
    }
    output.push_str(&format!(
        "\nexport class {class_name} {{\n  /** Configured request transport for direct operations and generated framework hooks. */\n  readonly transport: ClientInstance\n"
    ));
    for operation in &api.operations {
        let function = lower_camel_identifier(&operation.id);
        output.push_str(&format!("  readonly {function}: typeof {function}\n"));
        if pagination(operation).is_some() {
            output.push_str(&format!(
                "  readonly {function}Pages: (options: Parameters<typeof {function}>[0]) => AsyncIterable<Awaited<ReturnType<typeof {function}>>>\n"
            ));
        }
    }
    output.push_str(
        "\n  constructor(config: ClientConfig = {}) {\n    this.transport = createClient(config)\n",
    );
    for operation in &api.operations {
        let function = lower_camel_identifier(&operation.id);
        output.push_str(&format!(
            "    this.{function} = ((options: Parameters<typeof {function}>[0]) => {function}({{ ...options, client: this.transport }})) as typeof {function}\n"
        ));
        if let Some(pagination) = pagination(operation) {
            output.push_str(&render_pagination_iterator(
                &function,
                &function,
                &pagination,
            ));
        }
    }
    output.push_str("  }\n}\n");
    output
}

pub(crate) fn poolster_namespaced_sdk_client(
    api: &Api,
    class_name: &str,
    group_by_tag: bool,
    root: &str,
    runtime_dir: &str,
) -> Result<Vec<GeneratedFile>> {
    // A namespace's own methods, and (with `nested` grouping) its
    // sub-resources: `client.email.send()`, `client.email.campaigns.list()`.
    #[derive(Default)]
    struct Namespace<'a> {
        methods: Vec<(&'a Operation, String)>,
        children: BTreeMap<String, Vec<(&'a Operation, String)>>,
    }
    let mut groups: BTreeMap<String, Namespace> = BTreeMap::new();
    for operation in &api.operations {
        let namespace = sdk_namespace(operation);
        let group = groups.entry(namespace.clone()).or_default();
        match poolster_core::grouping::subresource(operation)
            .map(lower_camel_identifier)
            .filter(|child| !child.is_empty() && *child != namespace)
        {
            Some(child) => {
                let method = sdk_method_name(operation, &child);
                group
                    .children
                    .entry(child)
                    .or_default()
                    .push((operation, method));
            }
            None => {
                let method = sdk_method_name(operation, &namespace);
                group.methods.push((operation, method));
            }
        }
    }

    let mut client_types = Vec::new();
    let mut files = Vec::new();
    for (namespace, group) in &groups {
        let namespace_type = format!("{}Client", pascal_identifier(namespace));
        client_types.push((namespace.clone(), namespace_type.clone()));
        // A sub-resource's accessor wins over a method of the same name.
        let methods = resolved_resource_methods(&group.methods)
            .into_iter()
            .map(|(operation, name)| {
                if group.children.contains_key(&name) {
                    (operation, lower_camel_identifier(&operation.id))
                } else {
                    (operation, name)
                }
            })
            .collect::<Vec<_>>();
        let mut children = Vec::new();
        for (child, operations) in &group.children {
            let child_type = format!(
                "{}{}Client",
                pascal_identifier(namespace),
                pascal_identifier(child)
            );
            let chunks = render_resource_class(
                &mut files,
                &format!("{root}/resources/{namespace}/{child}"),
                &child_type,
                &resolved_resource_methods(operations),
                &[],
                group_by_tag,
                runtime_dir,
                3,
            )?;
            debug_assert!(!chunks.is_empty());
            children.push((child.clone(), child_type));
        }
        render_resource_class(
            &mut files,
            &format!("{root}/resources/{namespace}"),
            &namespace_type,
            &methods,
            &children,
            group_by_tag,
            runtime_dir,
            2,
        )?;
    }

    let mut output = String::from(&format!(
        "import type {{ ClientConfig, ClientInstance }} from './{runtime_dir}/client'\nimport {{ createClient }} from './{runtime_dir}/client'\n"
    ));
    for (namespace, namespace_type) in &client_types {
        output.push_str(&format!(
            "import {{ {namespace_type} }} from './resources/{namespace}'\n"
        ));
    }
    output.push_str(&format!(
        "\nexport class {class_name} {{\n  /** Configured request transport for direct operations and generated framework hooks. */\n  readonly transport: ClientInstance\n"
    ));
    for (namespace, namespace_type) in &client_types {
        output.push_str(&format!("  readonly {namespace}: {namespace_type}\n"));
    }
    output.push_str(
        "\n  constructor(config: ClientConfig = {}) {\n    this.transport = createClient(config)\n",
    );
    for (namespace, namespace_type) in &client_types {
        output.push_str(&format!(
            "    this.{namespace} = new {namespace_type}(this.transport)\n"
        ));
    }
    output.push_str("  }\n}\n");
    files.push(GeneratedFile::new(format!("{root}/client.ts"), output)?);
    Ok(files)
}

/// One resource class at `{base}.ts`: its methods in chunks under `{base}/`
/// and an accessor per child resource (`{base}/{child}.ts`). `depth` is how
/// far `{base}/` sits below the package root.
#[allow(clippy::too_many_arguments)]
fn render_resource_class(
    files: &mut Vec<GeneratedFile>,
    base: &str,
    class_type: &str,
    methods: &[(&Operation, String)],
    children: &[(String, String)],
    group_by_tag: bool,
    runtime_dir: &str,
    depth: usize,
) -> Result<Vec<(String, String)>> {
    let directory = base.rsplit('/').next().unwrap_or(base);
    let up = "../".repeat(depth - 1);
    let mut chunk_types = Vec::new();
    for (index, chunk) in methods.chunks(BARREL_EXPORTS_PER_FILE).enumerate() {
        let chunk_type = format!("{class_type}Operations{:04}", index + 1);
        let chunk_file = format!("operations_{:04}", index + 1);
        chunk_types.push((chunk_type.clone(), chunk_file.clone()));
        files.push(GeneratedFile::new(
            format!("{base}/{chunk_file}.ts"),
            render_namespaced_resource_chunk_at(
                chunk,
                &chunk_type,
                group_by_tag,
                runtime_dir,
                depth,
            ),
        )?);
    }
    let mut output = String::from(&format!(
        "import type {{ ClientInstance }} from '{up}{runtime_dir}/client'\n"
    ));
    for (chunk_type, chunk_file) in &chunk_types {
        output.push_str(&format!(
            "import {{ {chunk_type} }} from './{directory}/{chunk_file}'\n"
        ));
    }
    for (child, child_type) in children {
        output.push_str(&format!(
            "import {{ {child_type} }} from './{directory}/{child}'\n"
        ));
    }
    if chunk_types.is_empty() {
        output.push('\n');
    } else {
        output.push_str(&format!(
            "\nexport interface {class_type} extends {} {{}}\n\n",
            chunk_types
                .iter()
                .map(|(chunk_type, _)| chunk_type.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    output.push_str(&format!("export class {class_type} {{\n"));
    for (child, child_type) in children {
        output.push_str(&format!("  readonly {child}: {child_type}\n"));
    }
    if !children.is_empty() {
        output.push('\n');
    }
    output.push_str("  constructor(client: ClientInstance) {\n");
    if !chunk_types.is_empty() {
        output.push_str(&format!(
            "    Object.assign(this, {})\n",
            chunk_types
                .iter()
                .map(|(chunk_type, _)| format!("new {chunk_type}(client)"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for (child, child_type) in children {
        output.push_str(&format!("    this.{child} = new {child_type}(client)\n"));
    }
    output.push_str("  }\n}\n");
    files.push(GeneratedFile::new(format!("{base}.ts"), output)?);
    Ok(chunk_types)
}

pub(crate) fn resolved_resource_methods<'a>(
    operations: &'a [(&'a Operation, String)],
) -> Vec<(&'a Operation, String)> {
    let mut names = std::collections::BTreeSet::new();
    operations
        .iter()
        .map(|(operation, proposed_name)| {
            let function = lower_camel_identifier(&operation.id);
            let name = if names.insert(proposed_name.clone()) {
                proposed_name.clone()
            } else {
                function
            };
            (*operation, name)
        })
        .collect()
}

/// `depth`: how far the chunk's directory sits below the package root
/// (`resources/email` is 2, `resources/email/campaigns` 3).
fn render_namespaced_resource_chunk_at(
    operations: &[(&Operation, String)],
    class_name: &str,
    group_by_tag: bool,
    runtime_dir: &str,
    depth: usize,
) -> String {
    let up = "../".repeat(depth);
    let mut output = String::from(&format!(
        "import type {{ ClientInstance }} from '{up}{runtime_dir}/client'\n"
    ));
    for (operation, _) in operations {
        let function = lower_camel_identifier(&operation.id);
        let module = operation_file_identifier(&operation.id);
        let group = if group_by_tag {
            operation_tag_directory(operation)
        } else {
            String::new()
        };
        let path = if group.is_empty() {
            format!("{up}clients/{module}")
        } else {
            format!("{up}clients/{group}/{module}")
        };
        output.push_str(&format!("import {{ {function} }} from '{path}'\n"));
    }
    if operations
        .iter()
        .any(|(operation, _)| pagination(operation).is_some())
    {
        output.push_str(pagination_helpers());
    }
    output.push_str(&format!("\nexport class {class_name} {{\n"));
    for (operation, name) in operations {
        let function = lower_camel_identifier(&operation.id);
        output.push_str(&format!("  readonly {name}: typeof {function}\n"));
        if pagination(operation).is_some() {
            output.push_str(&format!(
                "  readonly {name}Pages: (options: Parameters<typeof {function}>[0]) => AsyncIterable<Awaited<ReturnType<typeof {function}>>>\n"
            ));
        }
    }
    output.push_str("\n  constructor(client: ClientInstance) {\n");
    for (operation, name) in operations {
        let function = lower_camel_identifier(&operation.id);
        output.push_str(&format!(
            "    this.{name} = ((options: Parameters<typeof {function}>[0]) => {function}({{ ...options, client }})) as typeof {function}\n"
        ));
        if let Some(pagination) = pagination(operation) {
            output.push_str(&render_pagination_iterator_with_client(
                name,
                &function,
                &pagination,
                "client",
            ));
        }
    }
    output.push_str("  }\n}\n");
    output
}

pub(crate) fn sdk_namespace(operation: &Operation) -> String {
    operation_tag_directory_if_present(operation).unwrap_or_else(|| {
        operation
            .path
            .split('/')
            .filter(|segment| !segment.is_empty())
            .find(|segment| {
                !segment.starts_with('{')
                    && !segment.starts_with('v')
                    && *segment != "email"
                    && *segment != "api"
            })
            .map(lower_camel_identifier)
            .filter(|segment| !segment.is_empty())
            .unwrap_or_else(|| "api".into())
    })
}

pub(crate) fn sdk_method_name(operation: &Operation, namespace: &str) -> String {
    // One rule for every language (poolster_core::resource_naming).
    // A property name, so a reserved word (`delete`) needs no escaping.
    poolster_core::resource_naming::resource_method_name(operation, namespace)
}
