package java.lang.invoke;

public class Caller {
    interface Call {
        int apply(String text) throws Throwable;
    }

    public static int length(MethodHandle handle) throws Throwable {
        return (int) handle.invokeExact("abc");
    }

    public static int reference(MethodHandle handle) throws Throwable {
        Call call = handle::invokeExact;
        return call.apply("abcd");
    }

    public static boolean update(VarHandle handle, int[] array) {
        return handle.compareAndSet(array, 0, 1, 2) && (int) handle.get(array, 0) == 2;
    }

    static Object other(MethodHandle handle) throws Throwable {
        handle.invokeBasic(1L, null);
        return handle.notPolymorphic("name", 1, 2);
    }
}
