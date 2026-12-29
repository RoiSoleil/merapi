package org.eclipse.jdt.core.tests.compiler.regression;

import java.io.PrintStream;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.charset.StandardCharsets;
import java.util.Locale;
import java.util.Map;
import java.util.ResourceBundle;
import java.util.TreeMap;

import org.eclipse.jdt.core.compiler.IProblem;
import org.eclipse.jdt.internal.compiler.impl.CompilerOptions;
import org.eclipse.jdt.internal.compiler.problem.DefaultProblemFactory;
import org.eclipse.jdt.internal.compiler.problem.ProblemReporter;
import org.eclipse.jdt.internal.compiler.problem.ProblemSeverities;
import org.eclipse.jdt.internal.compiler.util.HashtableOfInt;

public final class MerapiTables {
	private MerapiTables() {
	}

	public static void main(String[] args) throws Exception {
		PrintStream out = new PrintStream(System.out, true, StandardCharsets.UTF_8);
		out.println("pub const DEFAULT_OPTIONS: &[(&str, &str)] = &[");
		for (Map.Entry<String, String> entry : new TreeMap<>(new CompilerOptions().getMap()).entrySet()) {
			out.println("    (" + quote(entry.getKey()) + ", " + quote(entry.getValue()) + "),");
		}
		out.println("];");
		out.println();
		HashtableOfInt templates = DefaultProblemFactory.loadMessageTemplates(Locale.ENGLISH);
		TreeMap<Integer, String> names = new TreeMap<>();
		for (Field field : IProblem.class.getFields()) {
			if (field.getType() == int.class && Modifier.isStatic(field.getModifiers())) {
				int id = field.getInt(null);
				if (templates.get((id & IProblem.IgnoreCategoriesMask) + 1) != null && !names.containsKey(id)) {
					names.put(id, field.getName());
				}
			}
		}
		out.println("pub const PROBLEMS: &[Problem] = &[");
		for (Map.Entry<Integer, String> entry : names.entrySet()) {
			int id = entry.getKey();
			String template = String.valueOf(templates.get((id & IProblem.IgnoreCategoriesMask) + 1));
			int irritant = ProblemReporter.getIrritant(id);
			String option = irritant == 0 ? null : CompilerOptions.optionKeyFromIrritant(irritant);
			String token = irritant == 0 ? null : CompilerOptions.warningTokenFromIrritant(irritant);
			out.println("    Problem { id: " + id + ", name: " + quote(entry.getValue()) + ", template: " + quote(template)
					+ ", option: " + optional(option) + ", token: " + optional(token)
					+ ", category: " + ProblemReporter.getProblemCategory(ProblemSeverities.Warning, id) + " },");
		}
		out.println("];");
		out.println();
		ResourceBundle bundle = ResourceBundle.getBundle("org.eclipse.jdt.internal.compiler.batch.messages", Locale.ENGLISH);
		TreeMap<String, String> batch = new TreeMap<>();
		for (String key : bundle.keySet()) {
			batch.put(key, bundle.getString(key));
		}
		out.println("pub const BATCH_MESSAGES: &[(&str, &str)] = &[");
		for (Map.Entry<String, String> entry : batch.entrySet()) {
			out.println("    (" + quote(entry.getKey()) + ", " + quote(entry.getValue()) + "),");
		}
		out.println("];");
	}

	private static String optional(String value) {
		return value == null ? "None" : "Some(" + quote(value) + ")";
	}

	private static String quote(String value) {
		StringBuilder builder = new StringBuilder("\"");
		for (char c : value.toCharArray()) {
			switch (c) {
				case '"' -> builder.append("\\\"");
				case '\\' -> builder.append("\\\\");
				case '\n' -> builder.append("\\n");
				case '\r' -> builder.append("\\r");
				case '\t' -> builder.append("\\t");
				default -> builder.append(c);
			}
		}
		return builder.append('"').toString();
	}
}
