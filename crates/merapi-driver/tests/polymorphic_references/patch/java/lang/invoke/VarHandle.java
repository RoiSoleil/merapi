package java.lang.invoke;

public abstract class VarHandle {
    public final native boolean compareAndSet(Object... args);

    public final native Object get(Object... args);
}
