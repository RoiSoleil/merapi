import java.util.function.*;
record V(String t, int q) implements Supplier<String> { public String get() { return t; } Runnable r() { return () -> System.out.println("x" + q); } }
