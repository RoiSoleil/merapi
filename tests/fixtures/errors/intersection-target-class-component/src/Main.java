import java.io.Serializable;

class Main {
    Object a = (String & Runnable) () -> { };
    Object b = (Object & Runnable) () -> { };
    Object c = (Runnable & Serializable) () -> { };
    Object d = (Number & Runnable) Main::m;

    static void m() { }
}
