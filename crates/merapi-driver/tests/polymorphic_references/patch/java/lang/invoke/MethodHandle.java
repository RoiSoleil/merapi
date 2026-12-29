package java.lang.invoke;

public abstract class MethodHandle {
    @interface PolymorphicSignature {
    }

    @PolymorphicSignature
    public final native Object invokeExact(Object... args) throws Throwable;

    @PolymorphicSignature
    final native Object invokeBasic(Object... args) throws Throwable;

    public final native Object notPolymorphic(String name, Object... args);
}
