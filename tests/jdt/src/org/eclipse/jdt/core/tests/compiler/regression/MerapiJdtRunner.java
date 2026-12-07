package org.eclipse.jdt.core.tests.compiler.regression;

import java.io.PrintWriter;
import java.lang.reflect.Modifier;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

import junit.framework.AssertionFailedError;
import junit.framework.Test;
import junit.framework.TestListener;
import junit.framework.TestResult;

public final class MerapiJdtRunner {
	private MerapiJdtRunner() {
	}

	public static void main(String[] args) throws Exception {
		Path results = Path.of(System.getProperty("merapi.results", "jdt-results"));
		Files.createDirectories(results);
		String filter = System.getProperty("merapi.filter");
		int[] totals = new int[2];
		StringBuilder summary = new StringBuilder();
		List<String> names = new ArrayList<>();
		for (String name : args) {
			if (name.equals("all")) {
				names.addAll(allTestClasses());
			} else {
				names.add(name);
			}
		}
		for (String name : names) {
			String className = name.contains(".") ? name : "org.eclipse.jdt.core.tests.compiler.regression." + name;
			try {
				runClass(className, results, filter, summary, totals);
			} catch (Throwable e) {
				String simple = className.substring(className.lastIndexOf('.') + 1);
				totals[0]++;
				Files.writeString(results.resolve(simple + ".txt"), "ERROR " + simple + "\n");
				Files.writeString(results.resolve(simple + ".failures.txt"), "=== " + simple + "\n" + e + "\n");
				String line = simple + ": 0/1 (class error: " + e + ")";
				summary.append(line).append('\n');
				System.err.println(line);
			}
		}
		summary.append(String.format("TOTAL: %d/%d%n", totals[1], totals[0]));
		Files.writeString(results.resolve("summary.txt"), summary.toString());
		System.err.print(summary);
		System.exit(0);
	}

	private static void runClass(String className, Path results, String filter, StringBuilder summary, int[] totals)
			throws Exception {
		{
			Class<?> testClass = Class.forName(className);
			for (String field : new String[] {"TESTS_PREFIX", "TESTS_NAMES", "TESTS_NUMBERS", "TESTS_RANGE"}) {
				testClass.getField(field).set(null, null);
			}
			if (filter != null) {
				testClass.getField("TESTS_NAMES").set(null, filter.split(","));
			}
			Test suite = (Test) testClass.getMethod("suite").invoke(null);
			Map<String, String> outcomes = new LinkedHashMap<>();
			Map<String, String> details = new LinkedHashMap<>();
			TestResult result = new TestResult();
			result.addListener(new TestListener() {
				@Override
				public void startTest(Test test) {
					outcomes.put(test.toString(), "PASS");
				}

				@Override
				public void endTest(Test test) {
				}

				@Override
				public void addFailure(Test test, AssertionFailedError e) {
					outcomes.put(test.toString(), "FAIL");
					details.put(test.toString(), String.valueOf(e.getMessage()));
				}

				@Override
				public void addError(Test test, Throwable e) {
					outcomes.put(test.toString(), "ERROR");
					details.put(test.toString(), e.toString());
				}
			});
			suite.run(result);
			int passed = (int) outcomes.values().stream().filter("PASS"::equals).count();
			totals[0] += outcomes.size();
			totals[1] += passed;
			String simple = testClass.getSimpleName();
			try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(results.resolve(simple + ".txt")))) {
				outcomes.forEach((test, outcome) -> out.println(outcome + " " + test));
			}
			try (PrintWriter out = new PrintWriter(Files.newBufferedWriter(results.resolve(simple + ".failures.txt")))) {
				details.forEach((test, message) -> {
					out.println("=== " + test);
					out.println(message);
				});
			}
			String line = String.format("%s: %d/%d (%.1f%%)", simple, passed, outcomes.size(),
					outcomes.isEmpty() ? 0.0 : 100.0 * passed / outcomes.size());
			summary.append(line).append('\n');
			System.err.println(line);
		}
	}

	private static List<String> allTestClasses() throws Exception {
		Path dir = Path.of(MerapiJdtRunner.class.getProtectionDomain().getCodeSource().getLocation().toURI())
				.resolve(MerapiJdtRunner.class.getPackageName().replace('.', '/'));
		List<String> names = new ArrayList<>();
		try (var files = Files.list(dir)) {
			for (Path file : files.sorted().toList()) {
				String fileName = file.getFileName().toString();
				if (!fileName.endsWith(".class") || fileName.contains("$")) {
					continue;
				}
				String simple = fileName.substring(0, fileName.length() - 6);
				Class<?> type;
				try {
					type = Class.forName(MerapiJdtRunner.class.getPackageName() + "." + simple, false,
							MerapiJdtRunner.class.getClassLoader());
				} catch (Throwable e) {
					continue;
				}
				if (Modifier.isAbstract(type.getModifiers()) || !junit.framework.TestCase.class.isAssignableFrom(type)
						|| SKIPPED.contains(simple)) {
					continue;
				}
				try {
					if (Modifier.isStatic(type.getMethod("suite").getModifiers())
							&& type.getMethod("suite").getDeclaringClass() == type) {
						names.add(simple);
					}
				} catch (NoSuchMethodException e) {
					continue;
				}
			}
		}
		return names;
	}

	private static final Set<String> SKIPPED = Set.of("TestAll", "TestAllRunJavac",
			"RunComparableTests", "TestAllPerformance");
}
