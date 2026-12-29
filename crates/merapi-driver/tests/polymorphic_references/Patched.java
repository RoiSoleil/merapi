import java.lang.invoke.Caller;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;

public class Patched {
    public static void main(String[] args) throws Throwable {
        MethodHandle length = MethodHandles.lookup().findVirtual(String.class, "length", MethodType.methodType(int.class));
        System.out.println(Caller.length(length) + " " + Caller.reference(length));
        System.out.println(Caller.update(MethodHandles.arrayElementVarHandle(int[].class), new int[] {1}));
    }
}
