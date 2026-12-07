package org.eclipse.jdt.core.tests.compiler.regression;

import java.io.PrintWriter;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.LinkedHashMap;
import java.util.Map;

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
		int totalRun = 0;
		int totalPassed = 0;
		StringBuilder summary = new StringBuilder();
		for (String name : args) {
			String className = name.contains(".") ? name : "org.eclipse.jdt.core.tests.compiler.regression." + name;
			Class<?> testClass = Class.forName(className);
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
			totalRun += outcomes.size();
			totalPassed += passed;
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
		summary.append(String.format("TOTAL: %d/%d%n", totalPassed, totalRun));
		Files.writeString(results.resolve("summary.txt"), summary.toString());
		System.err.print(summary);
		System.exit(0);
	}
}
