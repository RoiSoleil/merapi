package org.eclipse.jdt.core.tests.compiler.regression;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Properties;
import java.util.concurrent.TimeUnit;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public final class MerapiBridge {
	static final String BINARY = System.getProperty("merapi.binary");
	static final String JAVA_HOME = System.getProperty("merapi.java.home", System.getProperty("java.home"));
	static final long TIMEOUT = Long.getLong("merapi.timeout", 30);
	static final long MAX_RSS_KB = Long.getLong("merapi.max.rss.kb", 1_500_000);
	static final String MEMORY_MAX = System.getProperty("merapi.memory.max", "2G");
	private static final Pattern HEADER = Pattern.compile("\\A\\d+\\. (ERROR|WARNING|INFO) in (.*?) \\(at line (\\d+)\\)\n", Pattern.DOTALL);
	private static final Pattern HEADER_NO_LINE = Pattern.compile("\\A\\d+\\. (ERROR|WARNING|INFO) in (.*?)\n", Pattern.DOTALL);

	private MerapiBridge() {
	}

	public static boolean enabled() {
		return BINARY != null;
	}

	public static final class Result {
		public int exit;
		public String stdout;
		public String stderr;
		public String problemLog;
		public boolean hasErrors;
	}

	public static Result run(List<String> arguments, File workingDirectory) {
		List<String> command = new ArrayList<>();
		if (!MEMORY_MAX.isEmpty()) {
			command.addAll(List.of("systemd-run", "--user", "--scope", "-q", "-p", "MemoryMax=" + MEMORY_MAX, "-p",
					"MemorySwapMax=0"));
		}
		command.add(BINARY);
		command.add("--mode=ecj");
		command.addAll(arguments);
		ProcessBuilder builder = new ProcessBuilder(command);
		builder.environment().put("JAVA_HOME", JAVA_HOME);
		builder.environment().put("CLASSPATH", System.getProperty("java.class.path", ""));
		if (workingDirectory != null) {
			builder.directory(workingDirectory);
		}
		Result result = new Result();
		try {
			Process process;
			try {
				process = builder.start();
			} catch (IOException e) {
				throw new IllegalStateException("cannot start " + command.get(0)
						+ (MEMORY_MAX.isEmpty() ? "" : " (set -Dmerapi.memory.max= to run merapi without systemd-run)"), e);
			}
			process.getOutputStream().close();
			byte[][] streams = new byte[2][];
			Thread errReader = new Thread(() -> streams[1] = readAll(process.getErrorStream()));
			Thread outReader = new Thread(() -> streams[0] = readAll(process.getInputStream()));
			errReader.start();
			outReader.start();
			long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(TIMEOUT);
			while (!process.waitFor(100, TimeUnit.MILLISECONDS)) {
				if (System.nanoTime() > deadline || residentKilobytes(process.pid()) > MAX_RSS_KB) {
					process.destroyForcibly();
					process.waitFor();
					errReader.join();
					outReader.join();
					throw new IllegalStateException("merapi timed out or ran out of memory: " + command);
				}
			}
			errReader.join();
			outReader.join();
			result.exit = process.exitValue();
			if (result.exit > 128 && result.exit != 255) {
				throw new IllegalStateException("merapi was killed (exit " + result.exit + "): " + command);
			}
			result.stdout = new String(streams[0], StandardCharsets.UTF_8);
			result.stderr = new String(streams[1], StandardCharsets.UTF_8);
		} catch (IOException e) {
			throw new IllegalStateException(e);
		} catch (InterruptedException e) {
			Thread.currentThread().interrupt();
			throw new IllegalStateException(e);
		}
		return result;
	}

	private static long residentKilobytes(long pid) {
		try {
			for (String line : Files.readAllLines(Path.of("/proc/" + pid + "/status"))) {
				if (line.startsWith("VmRSS:")) {
					return Long.parseLong(line.replaceAll("[^0-9]", ""));
				}
			}
		} catch (IOException | RuntimeException e) {
			return 0;
		}
		return 0;
	}

	private static byte[] readAll(InputStream in) {
		try {
			return in.readAllBytes();
		} catch (IOException e) {
			return new byte[0];
		}
	}

	public static boolean runBatch(PrintWriter out, PrintWriter err, List<String> arguments) {
		Result result = run(arguments, null);
		out.print(result.stdout);
		out.flush();
		err.print(result.stderr);
		err.flush();
		return result.exit == 0;
	}

	public static Result compile(String[] testFiles, String[] classpaths, Map<String, String> options, String outputDir,
			boolean proceedOnError) {
		return compile(testFiles, classpaths, options, outputDir, proceedOnError, null);
	}

	public static Result compile(String[] testFiles, String[] classpaths, Map<String, String> options, String outputDir,
			boolean proceedOnError, String[] modules) {
		Path sources;
		try {
			sources = Files.createTempDirectory("merapi-jdt");
		} catch (IOException e) {
			throw new IllegalStateException(e);
		}
		try {
			List<String> arguments = new ArrayList<>();
			Properties properties = new Properties();
			for (Map.Entry<String, String> entry : options.entrySet()) {
				if (entry.getValue() != null) {
					properties.put(entry.getKey(), entry.getValue());
				}
			}
			Path prefs = sources.resolve("merapi.prefs");
			try (OutputStream stream = Files.newOutputStream(prefs)) {
				properties.store(stream, null);
			}
			arguments.add("-properties");
			arguments.add(prefs.toString());
			if (proceedOnError) {
				boolean fatal = "enabled".equals(options.get("org.eclipse.jdt.core.compiler.problem.fatalOptionalError"));
				arguments.add(fatal ? "-proceedOnError:Fatal" : "-proceedOnError");
			}
			StringBuilder classpath = new StringBuilder();
			if (classpaths != null) {
				for (String entry : classpaths) {
					if (isJdkLibrary(entry)) {
						continue;
					}
					if (classpath.length() > 0) {
						classpath.append(File.pathSeparatorChar);
					}
					classpath.append(entry);
				}
			}
			if (classpath.length() > 0) {
				arguments.add("-classpath");
				arguments.add(classpath.toString());
			}
			new File(outputDir).mkdirs();
			arguments.add("-d");
			arguments.add(outputDir);
			Path root = sources.resolve("src");
			Map<String, String> pathMap = new LinkedHashMap<>();
			boolean named = false;
			for (int i = 0; i < testFiles.length; i += 2) {
				String name = testFiles[i];
				String module = modules != null && i / 2 < modules.length ? modules[i / 2] : null;
				if (name.endsWith("module-info.java")) {
					module = declaredModule(testFiles[i + 1]);
				}
				if (module != null) {
					named = true;
				}
			}
			if (named) {
				arguments.add("--module-source-path");
				arguments.add(root.toString());
			}
			for (int i = 0; i < testFiles.length; i += 2) {
				String name = testFiles[i];
				String module = modules != null && i / 2 < modules.length ? modules[i / 2] : null;
				if (name.endsWith("module-info.java")) {
					module = declaredModule(testFiles[i + 1]);
					if (module != null) {
						name = module + "/module-info.java";
					}
				} else if (module != null && !name.startsWith(module + "/")) {
					name = module + "/" + name;
				}
				pathMap.put(name, testFiles[i]);
				Path file = root.resolve(name);
				Files.createDirectories(file.getParent());
				Files.writeString(file, testFiles[i + 1], StandardCharsets.UTF_8);
				arguments.add(file.toString());
			}
			Result result = run(arguments, root.toFile());
			result.problemLog = problemLog(result.stdout + result.stderr, root.toString() + File.separator, pathMap);
			result.hasErrors = result.problemLog.contains(". ERROR in ") || (result.exit != 0 && result.problemLog.isEmpty());
			if (result.exit != 0 && result.problemLog.isEmpty()) {
				result.problemLog = result.stdout + result.stderr;
			}
			return result;
		} catch (IOException e) {
			throw new IllegalStateException(e);
		} finally {
			deleteTree(sources);
		}
	}

	private static boolean isJdkLibrary(String entry) {
		String home = System.getProperty("java.home");
		return entry.startsWith(home) || entry.endsWith("jrt-fs.jar");
	}

	private static String stripComments(String source) {
		StringBuilder out = new StringBuilder(source.length());
		int i = 0;
		int n = source.length();
		while (i < n) {
			char c = source.charAt(i);
			if (c == '"' && i + 2 < n && source.charAt(i + 1) == '"' && source.charAt(i + 2) == '"') {
				out.append("\"\"\"");
				i += 3;
				while (i < n) {
					if (source.charAt(i) == '\\' && i + 1 < n) {
						out.append(source.charAt(i));
						out.append(source.charAt(i + 1));
						i += 2;
					} else if (source.charAt(i) == '"' && i + 2 < n && source.charAt(i + 1) == '"' && source.charAt(i + 2) == '"') {
						out.append("\"\"\"");
						i += 3;
						break;
					} else {
						out.append(source.charAt(i));
						i++;
					}
				}
			} else if (c == '"' || c == '\'') {
				char quote = c;
				out.append(c);
				i++;
				while (i < n) {
					char d = source.charAt(i);
					out.append(d);
					i++;
					if (d == '\\' && i < n) {
						out.append(source.charAt(i));
						i++;
					} else if (d == quote) {
						break;
					}
				}
			} else if (c == '/' && i + 1 < n && source.charAt(i + 1) == '/') {
				out.append(' ');
				i += 2;
				while (i < n && source.charAt(i) != '\n' && source.charAt(i) != '\r') {
					i++;
				}
			} else if (c == '/' && i + 1 < n && source.charAt(i + 1) == '*') {
				out.append(' ');
				i += 2;
				while (i < n && !(source.charAt(i) == '*' && i + 1 < n && source.charAt(i + 1) == '/')) {
					i++;
				}
				if (i < n) {
					i += 2;
				}
			} else {
				out.append(c);
				i++;
			}
		}
		return out.toString();
	}

	private static String declaredModule(String source) {
		Matcher matcher = Pattern
				.compile("(?m)^\\s*(?:@[A-Za-z_$][A-Za-z0-9_$.]*(?:\\s*\\([^)]*\\))?\\s*)*(?:open\\s+)?module\\s+([A-Za-z_$][A-Za-z0-9_$.]*)")
				.matcher(stripComments(source));
		return matcher.find() ? matcher.group(1) : null;
	}

	static String problemLog(String output, String sourceRoot) {
		return problemLog(output, sourceRoot, Map.of());
	}

	static String problemLog(String output, String sourceRoot, Map<String, String> pathMap) {
		Map<String, List<String>> units = new LinkedHashMap<>();
		String[] entries = output.replace("\r\n", "\n").split("----------\n");
		for (String entry : entries) {
			Matcher matcher = HEADER.matcher(entry);
			String severity;
			String path;
			String rest;
			if (matcher.find()) {
				severity = matcher.group(1);
				path = matcher.group(2);
				rest = " (at line " + matcher.group(3) + ")\n" + entry.substring(matcher.end());
			} else {
				Matcher noLine = HEADER_NO_LINE.matcher(entry);
				if (!noLine.find()) {
					continue;
				}
				severity = noLine.group(1);
				path = noLine.group(2);
				rest = "\n" + entry.substring(noLine.end());
			}
			if (path.startsWith(sourceRoot)) {
				String relative = path.substring(sourceRoot.length()).replace('\\', '/');
				path = pathMap.getOrDefault(relative, relative);
			}
			path = path.replace('/', '\\');
			units.computeIfAbsent(path, k -> new ArrayList<>()).add(severity + " in " + path + rest);
		}
		StringBuilder log = new StringBuilder();
		for (List<String> problems : units.values()) {
			log.append("----------\n");
			int count = 0;
			for (String problem : problems) {
				log.append(++count).append(". ").append(problem);
				if (!problem.endsWith("\n")) {
					log.append('\n');
				}
				log.append("----------\n");
			}
		}
		return log.toString();
	}

	private static void deleteTree(Path root) {
		try (var walk = Files.walk(root)) {
			walk.sorted(Comparator.reverseOrder()).forEach(p -> p.toFile().delete());
		} catch (IOException e) {
			root.toFile().deleteOnExit();
		}
	}
}
