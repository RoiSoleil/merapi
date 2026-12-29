import java.io.*; import java.util.function.*;
public class ThrowingConstructor<X extends Exception> { interface S extends Supplier<Object>, Serializable { } S s; ThrowingConstructor(int i) throws X { s = () -> i; } ThrowingConstructor(String t) throws IOException { s = () -> t; } ThrowingConstructor() { s = () -> "v"; } }
