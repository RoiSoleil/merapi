package p;

import java.util.List;

public class A {
    private static class Hidden {}

    static class Pkg {}

    public static Hidden h() {
        return null;
    }

    public static Pkg pk() {
        return null;
    }

    public static List<Hidden> hs() {
        return null;
    }
}
