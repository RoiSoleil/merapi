import java.lang.invoke.*;
public class Handles {
    interface Action { Object run() throws Throwable; }
    interface Get<T> { T get(Handles m); }
    interface GetInt { int get(Handles m); }
    interface Set { void set(Handles m, int v); }
    interface Cas { boolean cas(Handles m, int a, int b); }
    interface CasBox { Object cas(Handles m, Integer a, Integer b); }
    interface CasDrop { void cas(Handles m, int a, int b); }
    interface Exchange { int cas(Handles m, int a, int b); }
    interface Update { int update(Handles m, int v); }
    interface UpdateDrop { void update(Handles m, int v); }
    interface Element { String get(String[] a, int i); }
    interface Static { int get(); }
    int value = 5;
    static int shared = 8;
    static void show(String name, Action a) {
        try { System.out.println(name + " " + a.run()); }
        catch (Throwable t) { System.out.println(name + " " + t.getClass().getName()); }
    }
    public static void main(String[] args) throws Throwable {
        Handles m = new Handles();
        VarHandle h = MethodHandles.lookup().findVarHandle(Handles.class, "value", int.class);
        VarHandle s = MethodHandles.lookup().findStaticVarHandle(Handles.class, "shared", int.class);
        VarHandle e = MethodHandles.arrayElementVarHandle(String[].class);
        show("element", () -> ((Element) e::get).get(new String[] {"a", "b"}, 1));
        show("static", () -> ((Static) s::get).get());
        show("get", () -> { GetInt g = h::get; return g.get(m); });
        show("getBox", () -> { Get<Integer> g = h::get; return g.get(m); });
        show("getVolatile", () -> { GetInt g = h::getVolatile; return g.get(m); });
        show("getVolatileBox", () -> { Get<Integer> g = h::getVolatile; return g.get(m); });
        show("getOpaque", () -> { GetInt g = h::getOpaque; return g.get(m); });
        show("getOpaqueBox", () -> { Get<Integer> g = h::getOpaque; return g.get(m); });
        show("getAcquire", () -> { GetInt g = h::getAcquire; return g.get(m); });
        show("getAcquireBox", () -> { Get<Integer> g = h::getAcquire; return g.get(m); });
        show("set", () -> { Set g = h::set; g.set(m, 20); return m.value; });
        show("setVolatile", () -> { Set g = h::setVolatile; g.set(m, 21); return m.value; });
        show("setOpaque", () -> { Set g = h::setOpaque; g.set(m, 22); return m.value; });
        show("setRelease", () -> { Set g = h::setRelease; g.set(m, 23); return m.value; });
        show("compareAndSet", () -> { Cas g = h::compareAndSet; m.value = 1; return g.cas(m, 2, 3) + " " + m.value; });
        show("compareAndSetBox", () -> { CasBox g = h::compareAndSet; m.value = 1; return g.cas(m, 2, 3); });
        show("compareAndSetDrop", () -> { CasDrop g = h::compareAndSet; m.value = 1; g.cas(m, 2, 3); return m.value; });
        show("weakCompareAndSetPlain", () -> { Cas g = h::weakCompareAndSetPlain; m.value = 1; return g.cas(m, 2, 3) + " " + m.value; });
        show("weakCompareAndSetPlainBox", () -> { CasBox g = h::weakCompareAndSetPlain; m.value = 1; return g.cas(m, 2, 3); });
        show("weakCompareAndSetPlainDrop", () -> { CasDrop g = h::weakCompareAndSetPlain; m.value = 1; g.cas(m, 2, 3); return m.value; });
        show("weakCompareAndSet", () -> { Cas g = h::weakCompareAndSet; m.value = 1; return g.cas(m, 2, 3) + " " + m.value; });
        show("weakCompareAndSetBox", () -> { CasBox g = h::weakCompareAndSet; m.value = 1; return g.cas(m, 2, 3); });
        show("weakCompareAndSetDrop", () -> { CasDrop g = h::weakCompareAndSet; m.value = 1; g.cas(m, 2, 3); return m.value; });
        show("weakCompareAndSetAcquire", () -> { Cas g = h::weakCompareAndSetAcquire; m.value = 1; return g.cas(m, 2, 3) + " " + m.value; });
        show("weakCompareAndSetAcquireBox", () -> { CasBox g = h::weakCompareAndSetAcquire; m.value = 1; return g.cas(m, 2, 3); });
        show("weakCompareAndSetAcquireDrop", () -> { CasDrop g = h::weakCompareAndSetAcquire; m.value = 1; g.cas(m, 2, 3); return m.value; });
        show("weakCompareAndSetRelease", () -> { Cas g = h::weakCompareAndSetRelease; m.value = 1; return g.cas(m, 2, 3) + " " + m.value; });
        show("weakCompareAndSetReleaseBox", () -> { CasBox g = h::weakCompareAndSetRelease; m.value = 1; return g.cas(m, 2, 3); });
        show("weakCompareAndSetReleaseDrop", () -> { CasDrop g = h::weakCompareAndSetRelease; m.value = 1; g.cas(m, 2, 3); return m.value; });
        show("compareAndExchange", () -> { Exchange g = h::compareAndExchange; m.value = 1; return g.cas(m, 1, 3) + " " + m.value; });
        show("compareAndExchangeAcquire", () -> { Exchange g = h::compareAndExchangeAcquire; m.value = 1; return g.cas(m, 1, 3) + " " + m.value; });
        show("compareAndExchangeRelease", () -> { Exchange g = h::compareAndExchangeRelease; m.value = 1; return g.cas(m, 1, 3) + " " + m.value; });
        show("getAndSet", () -> { Update g = h::getAndSet; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndSetDrop", () -> { UpdateDrop g = h::getAndSet; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndSetAcquire", () -> { Update g = h::getAndSetAcquire; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndSetAcquireDrop", () -> { UpdateDrop g = h::getAndSetAcquire; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndSetRelease", () -> { Update g = h::getAndSetRelease; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndSetReleaseDrop", () -> { UpdateDrop g = h::getAndSetRelease; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndAdd", () -> { Update g = h::getAndAdd; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndAddDrop", () -> { UpdateDrop g = h::getAndAdd; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndAddAcquire", () -> { Update g = h::getAndAddAcquire; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndAddAcquireDrop", () -> { UpdateDrop g = h::getAndAddAcquire; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndAddRelease", () -> { Update g = h::getAndAddRelease; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndAddReleaseDrop", () -> { UpdateDrop g = h::getAndAddRelease; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseOr", () -> { Update g = h::getAndBitwiseOr; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseOrDrop", () -> { UpdateDrop g = h::getAndBitwiseOr; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseOrAcquire", () -> { Update g = h::getAndBitwiseOrAcquire; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseOrAcquireDrop", () -> { UpdateDrop g = h::getAndBitwiseOrAcquire; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseOrRelease", () -> { Update g = h::getAndBitwiseOrRelease; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseOrReleaseDrop", () -> { UpdateDrop g = h::getAndBitwiseOrRelease; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseAnd", () -> { Update g = h::getAndBitwiseAnd; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseAndDrop", () -> { UpdateDrop g = h::getAndBitwiseAnd; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseAndAcquire", () -> { Update g = h::getAndBitwiseAndAcquire; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseAndAcquireDrop", () -> { UpdateDrop g = h::getAndBitwiseAndAcquire; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseAndRelease", () -> { Update g = h::getAndBitwiseAndRelease; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseAndReleaseDrop", () -> { UpdateDrop g = h::getAndBitwiseAndRelease; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseXor", () -> { Update g = h::getAndBitwiseXor; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseXorDrop", () -> { UpdateDrop g = h::getAndBitwiseXor; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseXorAcquire", () -> { Update g = h::getAndBitwiseXorAcquire; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseXorAcquireDrop", () -> { UpdateDrop g = h::getAndBitwiseXorAcquire; m.value = 6; g.update(m, 3); return m.value; });
        show("getAndBitwiseXorRelease", () -> { Update g = h::getAndBitwiseXorRelease; m.value = 6; return g.update(m, 3) + " " + m.value; });
        show("getAndBitwiseXorReleaseDrop", () -> { UpdateDrop g = h::getAndBitwiseXorRelease; m.value = 6; g.update(m, 3); return m.value; });
    }
}
