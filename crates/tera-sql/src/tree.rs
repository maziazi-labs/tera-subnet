//! The traversal of the tree of a statement (Dokumentasi.md section 6.3).
//!
//! The traversal reaches every node of the tree of a statement, so that the guard sees every
//! function, every placeholder and every table of a statement, and so that the renderer writes
//! every value of a parameter into the tree.
//!
//! The list of the messages comes from the protobuf of `pg_query` 18.1.0, the protobuf of
//! PostgreSQL 18. A message that holds no node is a leaf, and the traversal does not descend
//! into it. A message that holds a node and that the traversal does not know is an error: the
//! guard refuses a statement it does not understand, and the renderer refuses to render one.

use pg_query::NodeEnum;
use pg_query::protobuf::Node;

/// A node of the tree that the traversal does not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownNode {
    /// The name of the node, as the schema of `pg_query` writes it.
    pub name: String,
}

impl std::fmt::Display for UnknownNode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "the node {} is not known", self.name)
    }
}

impl std::error::Error for UnknownNode {}

/// The children of a node of the tree.
trait Children {
    /// The children of this node.
    fn children(&mut self) -> Vec<&mut Node>;
}

/// Write the children of a node of the tree.
///
/// The fields of the protobuf of `pg_query` are read here: a list of nodes, a field that holds
/// one node, and a field that holds another message, which holds nodes of its own.
macro_rules! children {
    ($name:ident, list: [$($list:ident),* $(,)?], one: [$($one:ident),* $(,)?],
     nested_one: [$($nested_one_field:ident: $nested_one_type:ident),* $(,)?],
     nested_list: [$($nested_list_field:ident: $nested_list_type:ident),* $(,)?]) => {
        impl Children for pg_query::protobuf::$name {
            fn children(&mut self) -> Vec<&mut Node> {
                let mut children = Vec::new();
                $(children.extend(self.$list.iter_mut());)*
                $(children.extend(self.$one.as_mut().map(|child| &mut **child));)*
                $(if let Some(child) = self.$nested_one_field.as_mut() {
                    children.extend(child.children());
                })*
                $(children.extend(
                    self.$nested_list_field.iter_mut().flat_map(|child| child.children()),
                );)*
                children
            }
        }
    };
}

// The children of every message that holds a node.
children!(AArrayExpr, list: [elements], one: [], nested_one: [], nested_list: []);
children!(AExpr, list: [name], one: [lexpr, rexpr], nested_one: [], nested_list: []);
children!(AIndices, list: [], one: [lidx, uidx], nested_one: [], nested_list: []);
children!(AIndirection, list: [indirection], one: [arg], nested_one: [], nested_list: []);
children!(AccessPriv, list: [cols], one: [], nested_one: [], nested_list: []);
children!(Aggref, list: [aggargtypes, aggdirectargs, args, aggorder, aggdistinct], one: [xpr, aggfilter], nested_one: [], nested_list: []);
children!(Alias, list: [colnames], one: [], nested_one: [], nested_list: []);
children!(AlterCollationStmt, list: [collname], one: [], nested_one: [], nested_list: []);
children!(AlterDatabaseSetStmt, list: [], one: [], nested_one: [setstmt: VariableSetStmt], nested_list: []);
children!(AlterDatabaseStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(AlterDefaultPrivilegesStmt, list: [options], one: [], nested_one: [action: GrantStmt], nested_list: []);
children!(AlterDomainStmt, list: [type_name], one: [def], nested_one: [], nested_list: []);
children!(AlterEnumStmt, list: [type_name], one: [], nested_one: [], nested_list: []);
children!(AlterExtensionContentsStmt, list: [], one: [object], nested_one: [], nested_list: []);
children!(AlterExtensionStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(AlterFdwStmt, list: [func_options, options], one: [], nested_one: [], nested_list: []);
children!(AlterForeignServerStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(AlterFunctionStmt, list: [actions], one: [], nested_one: [func: ObjectWithArgs], nested_list: []);
children!(AlterObjectDependsStmt, list: [], one: [object], nested_one: [relation: RangeVar], nested_list: []);
children!(AlterObjectSchemaStmt, list: [], one: [object], nested_one: [relation: RangeVar], nested_list: []);
children!(AlterOpFamilyStmt, list: [opfamilyname, items], one: [], nested_one: [], nested_list: []);
children!(AlterOperatorStmt, list: [options], one: [], nested_one: [opername: ObjectWithArgs], nested_list: []);
children!(AlterOwnerStmt, list: [], one: [object], nested_one: [relation: RangeVar], nested_list: []);
children!(AlterPolicyStmt, list: [roles], one: [qual, with_check], nested_one: [table: RangeVar], nested_list: []);
children!(AlterPublicationStmt, list: [options, pubobjects], one: [], nested_one: [], nested_list: []);
children!(AlterRoleSetStmt, list: [], one: [], nested_one: [setstmt: VariableSetStmt], nested_list: []);
children!(AlterRoleStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(AlterSeqStmt, list: [options], one: [], nested_one: [sequence: RangeVar], nested_list: []);
children!(AlterStatsStmt, list: [defnames], one: [stxstattarget], nested_one: [], nested_list: []);
children!(AlterSubscriptionStmt, list: [publication, options], one: [], nested_one: [], nested_list: []);
children!(AlterSystemStmt, list: [], one: [], nested_one: [setstmt: VariableSetStmt], nested_list: []);
children!(AlterTableCmd, list: [], one: [def], nested_one: [], nested_list: []);
children!(AlterTableMoveAllStmt, list: [roles], one: [], nested_one: [], nested_list: []);
children!(AlterTableSpaceOptionsStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(AlterTableStmt, list: [cmds], one: [], nested_one: [relation: RangeVar], nested_list: []);
children!(AlterTsConfigurationStmt, list: [cfgname, tokentype, dicts], one: [], nested_one: [], nested_list: []);
children!(AlterTsDictionaryStmt, list: [dictname, options], one: [], nested_one: [], nested_list: []);
children!(AlterTypeStmt, list: [type_name, options], one: [], nested_one: [], nested_list: []);
children!(AlterUserMappingStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(AlternativeSubPlan, list: [subplans], one: [xpr], nested_one: [], nested_list: []);
children!(ArrayCoerceExpr, list: [], one: [xpr, arg, elemexpr], nested_one: [], nested_list: []);
children!(ArrayExpr, list: [elements], one: [xpr], nested_one: [], nested_list: []);
children!(BoolExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(BooleanTest, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(CallStmt, list: [outargs], one: [], nested_one: [funccall: FuncCall, funcexpr: FuncExpr], nested_list: []);
children!(CaseExpr, list: [args], one: [xpr, arg, defresult], nested_one: [], nested_list: []);
children!(CaseTestExpr, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(CaseWhen, list: [], one: [xpr, expr, result], nested_one: [], nested_list: []);
children!(ClusterStmt, list: [params], one: [], nested_one: [relation: RangeVar], nested_list: []);
children!(CoalesceExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(CoerceToDomain, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(CoerceToDomainValue, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(CoerceViaIo, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(CollateClause, list: [collname], one: [arg], nested_one: [], nested_list: []);
children!(CollateExpr, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(ColumnDef, list: [constraints, fdwoptions], one: [raw_default, cooked_default], nested_one: [type_name: TypeName, identity_sequence: RangeVar, coll_clause: CollateClause], nested_list: []);
children!(ColumnRef, list: [fields], one: [], nested_one: [], nested_list: []);
children!(CommentStmt, list: [], one: [object], nested_one: [], nested_list: []);
children!(CommonTableExpr, list: [aliascolnames, ctecolnames, ctecoltypes, ctecoltypmods, ctecolcollations], one: [ctequery], nested_one: [search_clause: CteSearchClause, cycle_clause: CteCycleClause], nested_list: []);
children!(CompositeTypeStmt, list: [coldeflist], one: [], nested_one: [typevar: RangeVar], nested_list: []);
children!(Constraint, list: [keys, including, exclusions, options, fk_attrs, pk_attrs, fk_del_set_cols, old_conpfeqop], one: [raw_expr, where_clause], nested_one: [pktable: RangeVar], nested_list: []);
children!(ConstraintsSetStmt, list: [constraints], one: [], nested_one: [], nested_list: []);
children!(ConvertRowtypeExpr, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(CopyStmt, list: [attlist, options], one: [query, where_clause], nested_one: [relation: RangeVar], nested_list: []);
children!(CreateAmStmt, list: [handler_name], one: [], nested_one: [], nested_list: []);
children!(CreateCastStmt, list: [], one: [], nested_one: [sourcetype: TypeName, targettype: TypeName, func: ObjectWithArgs], nested_list: []);
children!(CreateConversionStmt, list: [conversion_name, func_name], one: [], nested_one: [], nested_list: []);
children!(CreateDomainStmt, list: [domainname, constraints], one: [], nested_one: [type_name: TypeName, coll_clause: CollateClause], nested_list: []);
children!(CreateEnumStmt, list: [type_name, vals], one: [], nested_one: [], nested_list: []);
children!(CreateEventTrigStmt, list: [whenclause, funcname], one: [], nested_one: [], nested_list: []);
children!(CreateExtensionStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(CreateFdwStmt, list: [func_options, options], one: [], nested_one: [], nested_list: []);
children!(CreateForeignServerStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(CreateForeignTableStmt, list: [options], one: [], nested_one: [base_stmt: CreateStmt], nested_list: []);
children!(CreateFunctionStmt, list: [funcname, parameters, options], one: [sql_body], nested_one: [return_type: TypeName], nested_list: []);
children!(CreateOpClassItem, list: [order_family, class_args], one: [], nested_one: [name: ObjectWithArgs, storedtype: TypeName], nested_list: []);
children!(CreateOpClassStmt, list: [opclassname, opfamilyname, items], one: [], nested_one: [datatype: TypeName], nested_list: []);
children!(CreateOpFamilyStmt, list: [opfamilyname], one: [], nested_one: [], nested_list: []);
children!(CreatePLangStmt, list: [plhandler, plinline, plvalidator], one: [], nested_one: [], nested_list: []);
children!(CreatePolicyStmt, list: [roles], one: [qual, with_check], nested_one: [table: RangeVar], nested_list: []);
children!(CreatePublicationStmt, list: [options, pubobjects], one: [], nested_one: [], nested_list: []);
children!(CreateRangeStmt, list: [type_name, params], one: [], nested_one: [], nested_list: []);
children!(CreateRoleStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(CreateSchemaStmt, list: [schema_elts], one: [], nested_one: [], nested_list: []);
children!(CreateSeqStmt, list: [options], one: [], nested_one: [sequence: RangeVar], nested_list: []);
children!(CreateStatsStmt, list: [defnames, stat_types, exprs, relations], one: [], nested_one: [], nested_list: []);
children!(CreateStmt, list: [table_elts, inh_relations, constraints, nnconstraints, options], one: [], nested_one: [relation: RangeVar, partbound: PartitionBoundSpec, partspec: PartitionSpec, of_typename: TypeName], nested_list: []);
children!(CreateSubscriptionStmt, list: [publication, options], one: [], nested_one: [], nested_list: []);
children!(CreateTableAsStmt, list: [], one: [query], nested_one: [into: IntoClause], nested_list: []);
children!(CreateTableSpaceStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(CreateTransformStmt, list: [], one: [], nested_one: [type_name: TypeName, fromsql: ObjectWithArgs, tosql: ObjectWithArgs], nested_list: []);
children!(CreateTrigStmt, list: [funcname, args, columns, transition_rels], one: [when_clause], nested_one: [relation: RangeVar, constrrel: RangeVar], nested_list: []);
children!(CreateUserMappingStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(CreatedbStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(CteCycleClause, list: [cycle_col_list], one: [cycle_mark_value, cycle_mark_default], nested_one: [], nested_list: []);
children!(CteSearchClause, list: [search_col_list], one: [], nested_one: [], nested_list: []);
children!(CurrentOfExpr, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(DeclareCursorStmt, list: [], one: [query], nested_one: [], nested_list: []);
children!(DefElem, list: [], one: [arg], nested_one: [], nested_list: []);
children!(DefineStmt, list: [defnames, args, definition], one: [], nested_one: [], nested_list: []);
children!(DeleteStmt, list: [using_clause], one: [where_clause], nested_one: [relation: RangeVar, returning_clause: ReturningClause, with_clause: WithClause], nested_list: []);
children!(DistinctExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(DoStmt, list: [args], one: [], nested_one: [], nested_list: []);
children!(DropOwnedStmt, list: [roles], one: [], nested_one: [], nested_list: []);
children!(DropRoleStmt, list: [roles], one: [], nested_one: [], nested_list: []);
children!(DropStmt, list: [objects], one: [], nested_one: [], nested_list: []);
children!(DropdbStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(ExecuteStmt, list: [params], one: [], nested_one: [], nested_list: []);
children!(ExplainStmt, list: [options], one: [query], nested_one: [], nested_list: []);
children!(FieldSelect, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(FieldStore, list: [newvals, fieldnums], one: [xpr, arg], nested_one: [], nested_list: []);
children!(FromExpr, list: [fromlist], one: [quals], nested_one: [], nested_list: []);
children!(FuncCall, list: [funcname, args, agg_order], one: [agg_filter], nested_one: [over: WindowDef], nested_list: []);
children!(FuncExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(FunctionParameter, list: [], one: [defexpr], nested_one: [arg_type: TypeName], nested_list: []);
children!(GrantRoleStmt, list: [granted_roles, grantee_roles, opt], one: [], nested_one: [], nested_list: []);
children!(GrantStmt, list: [objects, privileges, grantees], one: [], nested_one: [], nested_list: []);
children!(GroupingFunc, list: [args, refs], one: [xpr], nested_one: [], nested_list: []);
children!(GroupingSet, list: [content], one: [], nested_one: [], nested_list: []);
children!(ImportForeignSchemaStmt, list: [table_list, options], one: [], nested_one: [], nested_list: []);
children!(IndexElem, list: [collation, opclass, opclassopts], one: [expr], nested_one: [], nested_list: []);
children!(IndexStmt, list: [index_params, index_including_params, options, exclude_op_names], one: [where_clause], nested_one: [relation: RangeVar], nested_list: []);
children!(InferClause, list: [index_elems], one: [where_clause], nested_one: [], nested_list: []);
children!(InferenceElem, list: [], one: [xpr, expr], nested_one: [], nested_list: []);
children!(InsertStmt, list: [cols], one: [select_stmt], nested_one: [relation: RangeVar, returning_clause: ReturningClause, with_clause: WithClause], nested_list: []);
children!(IntList, list: [items], one: [], nested_one: [], nested_list: []);
children!(IntoClause, list: [col_names, options], one: [], nested_one: [rel: RangeVar, view_query: Query], nested_list: []);
children!(JoinExpr, list: [using_clause], one: [larg, rarg, quals], nested_one: [join_using_alias: Alias, alias: Alias], nested_list: []);
children!(JsonAggConstructor, list: [agg_order], one: [agg_filter], nested_one: [output: JsonOutput, over: WindowDef], nested_list: []);
children!(JsonArgument, list: [], one: [], nested_one: [val: JsonValueExpr], nested_list: []);
children!(JsonArrayAgg, list: [], one: [], nested_one: [arg: JsonValueExpr], nested_list: []);
children!(JsonArrayConstructor, list: [exprs], one: [], nested_one: [output: JsonOutput], nested_list: []);
children!(JsonArrayQueryConstructor, list: [], one: [query], nested_one: [output: JsonOutput], nested_list: []);
children!(JsonBehavior, list: [], one: [expr], nested_one: [], nested_list: []);
children!(JsonConstructorExpr, list: [args], one: [xpr, func, coercion], nested_one: [], nested_list: []);
children!(JsonExpr, list: [passing_names, passing_values], one: [xpr, formatted_expr, path_spec], nested_one: [on_empty: JsonBehavior, on_error: JsonBehavior], nested_list: []);
children!(JsonFuncExpr, list: [passing], one: [pathspec], nested_one: [context_item: JsonValueExpr, output: JsonOutput, on_empty: JsonBehavior, on_error: JsonBehavior], nested_list: []);
children!(JsonIsPredicate, list: [], one: [expr], nested_one: [], nested_list: []);
children!(JsonKeyValue, list: [], one: [key], nested_one: [value: JsonValueExpr], nested_list: []);
children!(JsonObjectAgg, list: [], one: [], nested_one: [arg: JsonKeyValue], nested_list: []);
children!(JsonObjectConstructor, list: [exprs], one: [], nested_one: [output: JsonOutput], nested_list: []);
children!(JsonOutput, list: [], one: [], nested_one: [type_name: TypeName], nested_list: []);
children!(JsonParseExpr, list: [], one: [], nested_one: [expr: JsonValueExpr, output: JsonOutput], nested_list: []);
children!(JsonScalarExpr, list: [], one: [expr], nested_one: [output: JsonOutput], nested_list: []);
children!(JsonSerializeExpr, list: [], one: [], nested_one: [expr: JsonValueExpr, output: JsonOutput], nested_list: []);
children!(JsonTable, list: [passing, columns], one: [], nested_one: [context_item: JsonValueExpr, pathspec: JsonTablePathSpec, on_error: JsonBehavior, alias: Alias], nested_list: []);
children!(JsonTableColumn, list: [columns], one: [], nested_one: [type_name: TypeName, pathspec: JsonTablePathSpec, on_empty: JsonBehavior, on_error: JsonBehavior], nested_list: []);
children!(JsonTablePathScan, list: [], one: [plan, child], nested_one: [], nested_list: []);
children!(JsonTablePathSpec, list: [], one: [string], nested_one: [], nested_list: []);
children!(JsonTableSiblingJoin, list: [], one: [plan, lplan, rplan], nested_one: [], nested_list: []);
children!(JsonValueExpr, list: [], one: [raw_expr, formatted_expr], nested_one: [], nested_list: []);
children!(List, list: [items], one: [], nested_one: [], nested_list: []);
children!(LockStmt, list: [relations], one: [], nested_one: [], nested_list: []);
children!(LockingClause, list: [locked_rels], one: [], nested_one: [], nested_list: []);
children!(MergeAction, list: [target_list, update_colnos], one: [qual], nested_one: [], nested_list: []);
children!(MergeStmt, list: [merge_when_clauses], one: [source_relation, join_condition], nested_one: [relation: RangeVar, returning_clause: ReturningClause, with_clause: WithClause], nested_list: []);
children!(MergeSupportFunc, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(MergeWhenClause, list: [target_list, values], one: [condition], nested_one: [], nested_list: []);
children!(MinMaxExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(MultiAssignRef, list: [], one: [source], nested_one: [], nested_list: []);
children!(NamedArgExpr, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(NextValueExpr, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(NullIfExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(NullTest, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(ObjectWithArgs, list: [objname, objargs, objfuncargs], one: [], nested_one: [], nested_list: []);
children!(OidList, list: [items], one: [], nested_one: [], nested_list: []);
children!(OnConflictClause, list: [target_list], one: [where_clause], nested_one: [infer: InferClause], nested_list: []);
children!(OnConflictExpr, list: [arbiter_elems, on_conflict_set, excl_rel_tlist], one: [arbiter_where, on_conflict_where], nested_one: [], nested_list: []);
children!(OpExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(Param, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(ParseResult, list: [], one: [], nested_one: [], nested_list: [stmts: RawStmt]);
children!(PartitionBoundSpec, list: [listdatums, lowerdatums, upperdatums], one: [], nested_one: [], nested_list: []);
children!(PartitionCmd, list: [], one: [], nested_one: [name: RangeVar, bound: PartitionBoundSpec], nested_list: []);
children!(PartitionElem, list: [collation, opclass], one: [expr], nested_one: [], nested_list: []);
children!(PartitionRangeDatum, list: [], one: [value], nested_one: [], nested_list: []);
children!(PartitionSpec, list: [part_params], one: [], nested_one: [], nested_list: []);
children!(PlAssignStmt, list: [indirection], one: [], nested_one: [val: SelectStmt], nested_list: []);
children!(PrepareStmt, list: [argtypes], one: [query], nested_one: [], nested_list: []);
children!(PublicationObjSpec, list: [], one: [], nested_one: [pubtable: PublicationTable], nested_list: []);
children!(PublicationTable, list: [columns], one: [where_clause], nested_one: [relation: RangeVar], nested_list: []);
children!(Query, list: [cte_list, rtable, rteperminfos, merge_action_list, target_list, returning_list, group_clause, grouping_sets, window_clause, distinct_clause, sort_clause, row_marks, constraint_deps, with_check_options], one: [utility_stmt, merge_join_condition, having_qual, limit_offset, limit_count, set_operations], nested_one: [jointree: FromExpr, on_conflict: OnConflictExpr], nested_list: []);
children!(RangeFunction, list: [functions, coldeflist], one: [], nested_one: [alias: Alias], nested_list: []);
children!(RangeSubselect, list: [], one: [subquery], nested_one: [alias: Alias], nested_list: []);
children!(RangeTableFunc, list: [namespaces, columns], one: [docexpr, rowexpr], nested_one: [alias: Alias], nested_list: []);
children!(RangeTableFuncCol, list: [], one: [colexpr, coldefexpr], nested_one: [type_name: TypeName], nested_list: []);
children!(RangeTableSample, list: [method, args], one: [relation, repeatable], nested_one: [], nested_list: []);
children!(RangeTblEntry, list: [joinaliasvars, joinleftcols, joinrightcols, functions, values_lists, coltypes, coltypmods, colcollations, groupexprs, security_quals], one: [], nested_one: [alias: Alias, eref: Alias, subquery: Query, join_using_alias: Alias, tablefunc: TableFunc], nested_list: []);
children!(RangeTblFunction, list: [funccolnames, funccoltypes, funccoltypmods, funccolcollations], one: [funcexpr], nested_one: [], nested_list: []);
children!(RangeVar, list: [], one: [], nested_one: [alias: Alias], nested_list: []);
children!(RawStmt, list: [], one: [stmt], nested_one: [], nested_list: []);
children!(ReassignOwnedStmt, list: [roles], one: [], nested_one: [], nested_list: []);
children!(RefreshMatViewStmt, list: [], one: [], nested_one: [relation: RangeVar], nested_list: []);
children!(ReindexStmt, list: [params], one: [], nested_one: [relation: RangeVar], nested_list: []);
children!(RelabelType, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(RenameStmt, list: [], one: [object], nested_one: [relation: RangeVar], nested_list: []);
children!(ResTarget, list: [indirection], one: [val], nested_one: [], nested_list: []);
children!(ReturnStmt, list: [], one: [returnval], nested_one: [], nested_list: []);
children!(ReturningClause, list: [options, exprs], one: [], nested_one: [], nested_list: []);
children!(ReturningExpr, list: [], one: [xpr, retexpr], nested_one: [], nested_list: []);
children!(RowCompareExpr, list: [opnos, opfamilies, inputcollids, largs, rargs], one: [xpr], nested_one: [], nested_list: []);
children!(RowExpr, list: [args, colnames], one: [xpr], nested_one: [], nested_list: []);
children!(RuleStmt, list: [actions], one: [where_clause], nested_one: [relation: RangeVar], nested_list: []);
children!(ScalarArrayOpExpr, list: [args], one: [xpr], nested_one: [], nested_list: []);
children!(SecLabelStmt, list: [], one: [object], nested_one: [], nested_list: []);
children!(SelectStmt, list: [distinct_clause, target_list, from_clause, group_clause, window_clause, values_lists, sort_clause, locking_clause], one: [where_clause, having_clause, limit_offset, limit_count], nested_one: [into_clause: IntoClause, with_clause: WithClause, larg: SelectStmt, rarg: SelectStmt], nested_list: []);
children!(SetOperationStmt, list: [col_types, col_typmods, col_collations, group_clauses], one: [larg, rarg], nested_one: [], nested_list: []);
children!(SetToDefault, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(SortBy, list: [use_op], one: [node], nested_one: [], nested_list: []);
children!(SqlValueFunction, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(StatsElem, list: [], one: [expr], nested_one: [], nested_list: []);
children!(SubLink, list: [oper_name], one: [xpr, testexpr, subselect], nested_one: [], nested_list: []);
children!(SubPlan, list: [param_ids, set_param, par_param, args], one: [xpr, testexpr], nested_one: [], nested_list: []);
children!(SubscriptingRef, list: [refupperindexpr, reflowerindexpr], one: [xpr, refexpr, refassgnexpr], nested_one: [], nested_list: []);
children!(TableFunc, list: [ns_uris, ns_names, colnames, coltypes, coltypmods, colcollations, colexprs, coldefexprs, colvalexprs, passingvalexprs], one: [docexpr, rowexpr, plan], nested_one: [], nested_list: []);
children!(TableLikeClause, list: [], one: [], nested_one: [relation: RangeVar], nested_list: []);
children!(TableSampleClause, list: [args], one: [repeatable], nested_one: [], nested_list: []);
children!(TargetEntry, list: [], one: [xpr, expr], nested_one: [], nested_list: []);
children!(TransactionStmt, list: [options], one: [], nested_one: [], nested_list: []);
children!(TruncateStmt, list: [relations], one: [], nested_one: [], nested_list: []);
children!(TypeCast, list: [], one: [arg], nested_one: [type_name: TypeName], nested_list: []);
children!(TypeName, list: [names, typmods, array_bounds], one: [], nested_one: [], nested_list: []);
children!(UpdateStmt, list: [target_list, from_clause], one: [where_clause], nested_one: [relation: RangeVar, returning_clause: ReturningClause, with_clause: WithClause], nested_list: []);
children!(VacuumRelation, list: [va_cols], one: [], nested_one: [relation: RangeVar], nested_list: []);
children!(VacuumStmt, list: [options, rels], one: [], nested_one: [], nested_list: []);
children!(Var, list: [], one: [xpr], nested_one: [], nested_list: []);
children!(VariableSetStmt, list: [args], one: [], nested_one: [], nested_list: []);
children!(ViewStmt, list: [aliases, options], one: [query], nested_one: [view: RangeVar], nested_list: []);
children!(WindowClause, list: [partition_clause, order_clause], one: [start_offset, end_offset], nested_one: [], nested_list: []);
children!(WindowDef, list: [partition_clause, order_clause], one: [start_offset, end_offset], nested_one: [], nested_list: []);
children!(WindowFunc, list: [args, run_condition], one: [xpr, aggfilter], nested_one: [], nested_list: []);
children!(WindowFuncRunCondition, list: [], one: [xpr, arg], nested_one: [], nested_list: []);
children!(WithCheckOption, list: [], one: [qual], nested_one: [], nested_list: []);
children!(WithClause, list: [ctes], one: [], nested_one: [], nested_list: []);
children!(XmlExpr, list: [named_args, arg_names, args], one: [xpr], nested_one: [], nested_list: []);
children!(XmlSerialize, list: [], one: [expr], nested_one: [type_name: TypeName], nested_list: []);

/// Walk the tree of every statement of a parse result and visit every node.
///
/// The visitor may change the node; the traversal then walks the new content of the node.
///
/// # Arguments
///
/// * `result` - the parse result to walk.
/// * `visit` - the visitor, which acts on every node of the tree.
pub fn walk_result<E>(
    result: &mut pg_query::protobuf::ParseResult,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    for statement in &mut result.stmts {
        let Some(node) = statement.stmt.as_mut() else {
            continue;
        };
        walk_mut(node, visit)?;
    }
    Ok(())
}

/// Walk the tree of a statement and visit every node.
///
/// The visitor may change the node; the traversal then walks the new content of the node.
///
/// # Arguments
///
/// * `node` - the node to walk.
/// * `visit` - the visitor, which acts on every node of the tree.
pub fn walk_mut<E>(
    node: &mut Node,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    visit(node)?;
    let Some(kind) = node.node.as_mut() else {
        return Ok(());
    };
    if is_leaf(kind) {
        return Ok(());
    }
    walk_group_0(kind, visit)
}

/// Walk the children of a node of the tree.
fn walk_children<E>(
    node: &mut impl Children,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    for child in node.children() {
        walk_mut(child, visit)?;
    }
    Ok(())
}

/// The name of a node, as the schema of `pg_query` writes it.
fn name_of(kind: &NodeEnum) -> String {
    let text = format!("{kind:?}");
    text.split('(').next().unwrap_or("node").to_string()
}

/// Walk the children of the nodes of the group 0 of the schema.
fn walk_group_0<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::AConst(_) | NodeEnum::AStar(_) | NodeEnum::AlterDatabaseRefreshCollStmt(_) => {
            Ok(())
        }
        NodeEnum::AArrayExpr(inner) => walk_children(inner, visit),
        NodeEnum::AExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AIndices(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AIndirection(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AccessPriv(inner) => walk_children(inner, visit),
        NodeEnum::Aggref(inner) => walk_children(&mut **inner, visit),
        NodeEnum::Alias(inner) => walk_children(inner, visit),
        NodeEnum::AlterCollationStmt(inner) => walk_children(inner, visit),
        other => walk_group_1(other, visit),
    }
}

/// Walk the children of the nodes of the group 1 of the schema.
fn walk_group_1<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::AlterEventTrigStmt(_) | NodeEnum::AlterExtensionContentsStmt(_) => Ok(()),
        NodeEnum::AlterDatabaseSetStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterDatabaseStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterDefaultPrivilegesStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterDomainStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AlterEnumStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterExtensionStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterFdwStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterForeignServerStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterFunctionStmt(inner) => walk_children(inner, visit),
        other => walk_group_2(other, visit),
    }
}

/// Walk the children of the nodes of the group 2 of the schema.
fn walk_group_2<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::AlterObjectDependsStmt(_) => Ok(()),
        NodeEnum::AlterObjectSchemaStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AlterOpFamilyStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterOperatorStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterOwnerStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AlterPolicyStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AlterPublicationStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterRoleSetStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterRoleStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterSeqStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterStatsStmt(inner) => walk_children(&mut **inner, visit),
        other => walk_group_3(other, visit),
    }
}

/// Walk the children of the nodes of the group 3 of the schema.
fn walk_group_3<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::AlterSubscriptionStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterSystemStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterTableCmd(inner) => walk_children(&mut **inner, visit),
        NodeEnum::AlterTableMoveAllStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterTableSpaceOptionsStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterTableStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterTsconfigurationStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterTsdictionaryStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterTypeStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlterUserMappingStmt(inner) => walk_children(inner, visit),
        NodeEnum::AlternativeSubPlan(inner) => walk_children(&mut **inner, visit),
        other => walk_group_4(other, visit),
    }
}

/// Walk the children of the nodes of the group 4 of the schema.
fn walk_group_4<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::AtalterConstraint(_)
        | NodeEnum::BitString(_)
        | NodeEnum::Boolean(_)
        | NodeEnum::CallContext(_) => Ok(()),
        NodeEnum::ArrayCoerceExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ArrayExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::BoolExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::BooleanTest(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CallStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CaseExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CaseTestExpr(inner) => walk_children(&mut **inner, visit),
        other => walk_group_5(other, visit),
    }
}

/// Walk the children of the nodes of the group 5 of the schema.
fn walk_group_5<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::CheckPointStmt(_) | NodeEnum::ClosePortalStmt(_) => Ok(()),
        NodeEnum::CaseWhen(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ClusterStmt(inner) => walk_children(inner, visit),
        NodeEnum::CoalesceExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CoerceToDomain(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CoerceToDomainValue(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CoerceViaIo(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CollateClause(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CollateExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ColumnDef(inner) => walk_children(&mut **inner, visit),
        other => walk_group_6(other, visit),
    }
}

/// Walk the children of the nodes of the group 6 of the schema.
fn walk_group_6<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::ColumnRef(inner) => walk_children(inner, visit),
        NodeEnum::CommentStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CommonTableExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CompositeTypeStmt(inner) => walk_children(inner, visit),
        NodeEnum::Constraint(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ConstraintsSetStmt(inner) => walk_children(inner, visit),
        NodeEnum::ConvertRowtypeExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CopyStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CreateAmStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateCastStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateConversionStmt(inner) => walk_children(inner, visit),
        other => walk_group_7(other, visit),
    }
}

/// Walk the children of the nodes of the group 7 of the schema.
fn walk_group_7<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::CreateDomainStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CreateEnumStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateEventTrigStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateExtensionStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateFdwStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateForeignServerStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateForeignTableStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateFunctionStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CreateOpClassItem(inner) => walk_children(inner, visit),
        NodeEnum::CreateOpClassStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateOpFamilyStmt(inner) => walk_children(inner, visit),
        other => walk_group_8(other, visit),
    }
}

/// Walk the children of the nodes of the group 8 of the schema.
fn walk_group_8<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::CreatePlangStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreatePolicyStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CreatePublicationStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateRangeStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateRoleStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateSchemaStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateSeqStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateStatsStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateSubscriptionStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateTableAsStmt(inner) => walk_children(&mut **inner, visit),
        other => walk_group_9(other, visit),
    }
}

/// Walk the children of the nodes of the group 9 of the schema.
fn walk_group_9<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::DeallocateStmt(_) => Ok(()),
        NodeEnum::CreateTableSpaceStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateTransformStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreateTrigStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CreateUserMappingStmt(inner) => walk_children(inner, visit),
        NodeEnum::CreatedbStmt(inner) => walk_children(inner, visit),
        NodeEnum::CtecycleClause(inner) => walk_children(&mut **inner, visit),
        NodeEnum::CtesearchClause(inner) => walk_children(inner, visit),
        NodeEnum::CurrentOfExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::DeclareCursorStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::DefElem(inner) => walk_children(&mut **inner, visit),
        other => walk_group_10(other, visit),
    }
}

/// Walk the children of the nodes of the group 10 of the schema.
fn walk_group_10<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::DiscardStmt(_)
        | NodeEnum::DropSubscriptionStmt(_)
        | NodeEnum::DropTableSpaceStmt(_)
        | NodeEnum::DropUserMappingStmt(_) => Ok(()),
        NodeEnum::DefineStmt(inner) => walk_children(inner, visit),
        NodeEnum::DeleteStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::DistinctExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::DoStmt(inner) => walk_children(inner, visit),
        NodeEnum::DropOwnedStmt(inner) => walk_children(inner, visit),
        NodeEnum::DropRoleStmt(inner) => walk_children(inner, visit),
        NodeEnum::DropStmt(inner) => walk_children(inner, visit),
        other => walk_group_11(other, visit),
    }
}

/// Walk the children of the nodes of the group 11 of the schema.
fn walk_group_11<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::FetchStmt(_) | NodeEnum::Float(_) => Ok(()),
        NodeEnum::DropdbStmt(inner) => walk_children(inner, visit),
        NodeEnum::ExecuteStmt(inner) => walk_children(inner, visit),
        NodeEnum::ExplainStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::FieldSelect(inner) => walk_children(&mut **inner, visit),
        NodeEnum::FieldStore(inner) => walk_children(&mut **inner, visit),
        NodeEnum::FromExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::FuncCall(inner) => walk_children(&mut **inner, visit),
        NodeEnum::FuncExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::FunctionParameter(inner) => walk_children(&mut **inner, visit),
        other => walk_group_12(other, visit),
    }
}

/// Walk the children of the nodes of the group 12 of the schema.
fn walk_group_12<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::InlineCodeBlock(_) => Ok(()),
        NodeEnum::GrantRoleStmt(inner) => walk_children(inner, visit),
        NodeEnum::GrantStmt(inner) => walk_children(inner, visit),
        NodeEnum::GroupingFunc(inner) => walk_children(&mut **inner, visit),
        NodeEnum::GroupingSet(inner) => walk_children(inner, visit),
        NodeEnum::ImportForeignSchemaStmt(inner) => walk_children(inner, visit),
        NodeEnum::IndexElem(inner) => walk_children(&mut **inner, visit),
        NodeEnum::IndexStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::InferClause(inner) => walk_children(&mut **inner, visit),
        NodeEnum::InferenceElem(inner) => walk_children(&mut **inner, visit),
        NodeEnum::InsertStmt(inner) => walk_children(&mut **inner, visit),
        other => walk_group_13(other, visit),
    }
}

/// Walk the children of the nodes of the group 13 of the schema.
fn walk_group_13<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::Integer(_) | NodeEnum::JsonArrayQueryConstructor(_) => Ok(()),
        NodeEnum::IntList(inner) => walk_children(inner, visit),
        NodeEnum::IntoClause(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JoinExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonAggConstructor(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonArgument(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonArrayAgg(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonArrayConstructor(inner) => walk_children(inner, visit),
        NodeEnum::JsonBehavior(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonConstructorExpr(inner) => walk_children(&mut **inner, visit),
        other => walk_group_14(other, visit),
    }
}

/// Walk the children of the nodes of the group 14 of the schema.
fn walk_group_14<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::JsonFormat(_) | NodeEnum::JsonReturning(_) => Ok(()),
        NodeEnum::JsonExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonFuncExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonIsPredicate(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonKeyValue(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonObjectAgg(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonObjectConstructor(inner) => walk_children(inner, visit),
        NodeEnum::JsonOutput(inner) => walk_children(inner, visit),
        NodeEnum::JsonParseExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonScalarExpr(inner) => walk_children(&mut **inner, visit),
        other => walk_group_15(other, visit),
    }
}

/// Walk the children of the nodes of the group 15 of the schema.
fn walk_group_15<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::JsonTablePath(_) | NodeEnum::ListenStmt(_) | NodeEnum::LoadStmt(_) => Ok(()),
        NodeEnum::JsonSerializeExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonTable(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonTableColumn(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonTablePathScan(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonTablePathSpec(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonTableSiblingJoin(inner) => walk_children(&mut **inner, visit),
        NodeEnum::JsonValueExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::List(inner) => walk_children(inner, visit),
        other => walk_group_16(other, visit),
    }
}

/// Walk the children of the nodes of the group 16 of the schema.
fn walk_group_16<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::NotifyStmt(_) => Ok(()),
        NodeEnum::LockStmt(inner) => walk_children(inner, visit),
        NodeEnum::LockingClause(inner) => walk_children(inner, visit),
        NodeEnum::MergeAction(inner) => walk_children(&mut **inner, visit),
        NodeEnum::MergeStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::MergeSupportFunc(inner) => walk_children(&mut **inner, visit),
        NodeEnum::MergeWhenClause(inner) => walk_children(&mut **inner, visit),
        NodeEnum::MinMaxExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::MultiAssignRef(inner) => walk_children(&mut **inner, visit),
        NodeEnum::NamedArgExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::NextValueExpr(inner) => walk_children(&mut **inner, visit),
        other => walk_group_17(other, visit),
    }
}

/// Walk the children of the nodes of the group 17 of the schema.
fn walk_group_17<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::ParamRef(_) => Ok(()),
        NodeEnum::NullIfExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::NullTest(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ObjectWithArgs(inner) => walk_children(inner, visit),
        NodeEnum::OidList(inner) => walk_children(inner, visit),
        NodeEnum::OnConflictClause(inner) => walk_children(&mut **inner, visit),
        NodeEnum::OnConflictExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::OpExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::Param(inner) => walk_children(&mut **inner, visit),
        NodeEnum::PartitionBoundSpec(inner) => walk_children(inner, visit),
        NodeEnum::PartitionCmd(inner) => walk_children(inner, visit),
        other => walk_group_18(other, visit),
    }
}

/// Walk the children of the nodes of the group 18 of the schema.
fn walk_group_18<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::PartitionElem(inner) => walk_children(&mut **inner, visit),
        NodeEnum::PartitionRangeDatum(inner) => walk_children(&mut **inner, visit),
        NodeEnum::PartitionSpec(inner) => walk_children(inner, visit),
        NodeEnum::PlassignStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::PrepareStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::PublicationObjSpec(inner) => walk_children(&mut **inner, visit),
        NodeEnum::PublicationTable(inner) => walk_children(&mut **inner, visit),
        NodeEnum::Query(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RangeFunction(inner) => walk_children(inner, visit),
        NodeEnum::RangeSubselect(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RangeTableFunc(inner) => walk_children(&mut **inner, visit),
        other => walk_group_19(other, visit),
    }
}

/// Walk the children of the nodes of the group 19 of the schema.
fn walk_group_19<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::RangeTblRef(_) => Ok(()),
        NodeEnum::RangeTableFuncCol(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RangeTableSample(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RangeTblEntry(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RangeTblFunction(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RangeVar(inner) => walk_children(inner, visit),
        NodeEnum::RawStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ReassignOwnedStmt(inner) => walk_children(inner, visit),
        NodeEnum::RefreshMatViewStmt(inner) => walk_children(inner, visit),
        NodeEnum::ReindexStmt(inner) => walk_children(inner, visit),
        NodeEnum::RelabelType(inner) => walk_children(&mut **inner, visit),
        other => walk_group_20(other, visit),
    }
}

/// Walk the children of the nodes of the group 20 of the schema.
fn walk_group_20<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::ReplicaIdentityStmt(_)
        | NodeEnum::ReturningOption(_)
        | NodeEnum::RoleSpec(_)
        | NodeEnum::RowMarkClause(_) => Ok(()),
        NodeEnum::RenameStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ResTarget(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ReturnStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ReturningClause(inner) => walk_children(inner, visit),
        NodeEnum::ReturningExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RowCompareExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::RowExpr(inner) => walk_children(&mut **inner, visit),
        other => walk_group_21(other, visit),
    }
}

/// Walk the children of the nodes of the group 21 of the schema.
fn walk_group_21<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::RtepermissionInfo(_) | NodeEnum::SortGroupClause(_) => Ok(()),
        NodeEnum::RuleStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::ScalarArrayOpExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SecLabelStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SelectStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SetOperationStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SetToDefault(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SortBy(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SqlvalueFunction(inner) => walk_children(&mut **inner, visit),
        NodeEnum::StatsElem(inner) => walk_children(&mut **inner, visit),
        other => walk_group_22(other, visit),
    }
}

/// Walk the children of the nodes of the group 22 of the schema.
fn walk_group_22<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::String(_) | NodeEnum::TriggerTransition(_) => Ok(()),
        NodeEnum::SubLink(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SubPlan(inner) => walk_children(&mut **inner, visit),
        NodeEnum::SubscriptingRef(inner) => walk_children(&mut **inner, visit),
        NodeEnum::TableFunc(inner) => walk_children(&mut **inner, visit),
        NodeEnum::TableLikeClause(inner) => walk_children(inner, visit),
        NodeEnum::TableSampleClause(inner) => walk_children(&mut **inner, visit),
        NodeEnum::TargetEntry(inner) => walk_children(&mut **inner, visit),
        NodeEnum::TransactionStmt(inner) => walk_children(inner, visit),
        NodeEnum::TruncateStmt(inner) => walk_children(inner, visit),
        other => walk_group_23(other, visit),
    }
}

/// Walk the children of the nodes of the group 23 of the schema.
fn walk_group_23<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::UnlistenStmt(_) | NodeEnum::VariableShowStmt(_) => Ok(()),
        NodeEnum::TypeCast(inner) => walk_children(&mut **inner, visit),
        NodeEnum::TypeName(inner) => walk_children(inner, visit),
        NodeEnum::UpdateStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::VacuumRelation(inner) => walk_children(inner, visit),
        NodeEnum::VacuumStmt(inner) => walk_children(inner, visit),
        NodeEnum::Var(inner) => walk_children(&mut **inner, visit),
        NodeEnum::VariableSetStmt(inner) => walk_children(inner, visit),
        NodeEnum::ViewStmt(inner) => walk_children(&mut **inner, visit),
        NodeEnum::WindowClause(inner) => walk_children(&mut **inner, visit),
        other => walk_group_24(other, visit),
    }
}

/// Walk the children of the nodes of the group 24 of the schema.
fn walk_group_24<E>(
    kind: &mut NodeEnum,
    visit: &mut impl FnMut(&mut Node) -> Result<(), E>,
) -> Result<(), E>
where
    E: From<UnknownNode>,
{
    match kind {
        NodeEnum::WindowFuncRunCondition(_) => Ok(()),
        NodeEnum::WindowDef(inner) => walk_children(&mut **inner, visit),
        NodeEnum::WindowFunc(inner) => walk_children(&mut **inner, visit),
        NodeEnum::WithCheckOption(inner) => walk_children(&mut **inner, visit),
        NodeEnum::WithClause(inner) => walk_children(inner, visit),
        NodeEnum::XmlExpr(inner) => walk_children(&mut **inner, visit),
        NodeEnum::XmlSerialize(inner) => walk_children(&mut **inner, visit),
        other => Err(UnknownNode {
            name: name_of(other),
        }
        .into()),
    }
}

/// Whether a node of the tree holds no child.
///
/// The leaves come from the protobuf of `pg_query`: a kind that holds no field of the type of a
/// node is a leaf.
fn is_leaf(kind: &NodeEnum) -> bool {
    matches!(
        kind,
        NodeEnum::AConst(_)
            | NodeEnum::AStar(_)
            | NodeEnum::AlterDatabaseRefreshCollStmt(_)
            | NodeEnum::AlterEventTrigStmt(_)
            | NodeEnum::AlterExtensionContentsStmt(_)
            | NodeEnum::AlterObjectDependsStmt(_)
            | NodeEnum::AtalterConstraint(_)
            | NodeEnum::BitString(_)
            | NodeEnum::Boolean(_)
            | NodeEnum::CallContext(_)
            | NodeEnum::CheckPointStmt(_)
            | NodeEnum::ClosePortalStmt(_)
            | NodeEnum::DeallocateStmt(_)
            | NodeEnum::DiscardStmt(_)
            | NodeEnum::DropSubscriptionStmt(_)
            | NodeEnum::DropTableSpaceStmt(_)
            | NodeEnum::DropUserMappingStmt(_)
            | NodeEnum::FetchStmt(_)
            | NodeEnum::Float(_)
            | NodeEnum::InlineCodeBlock(_)
            | NodeEnum::Integer(_)
            | NodeEnum::JsonArrayQueryConstructor(_)
            | NodeEnum::JsonFormat(_)
            | NodeEnum::JsonReturning(_)
            | NodeEnum::JsonTablePath(_)
            | NodeEnum::ListenStmt(_)
            | NodeEnum::LoadStmt(_)
            | NodeEnum::NotifyStmt(_)
            | NodeEnum::ParamRef(_)
            | NodeEnum::RangeTblRef(_)
            | NodeEnum::ReplicaIdentityStmt(_)
            | NodeEnum::ReturningOption(_)
            | NodeEnum::RoleSpec(_)
            | NodeEnum::RowMarkClause(_)
            | NodeEnum::RtepermissionInfo(_)
            | NodeEnum::SortGroupClause(_)
            | NodeEnum::String(_)
            | NodeEnum::TriggerTransition(_)
            | NodeEnum::UnlistenStmt(_)
            | NodeEnum::VariableShowStmt(_)
            | NodeEnum::WindowFuncRunCondition(_)
    )
}
