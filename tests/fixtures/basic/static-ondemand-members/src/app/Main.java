package app;

import static q.Holder.*;
import static r.Other.*;
import static java.util.Map.*;

public class Main {
    static Object types(Nested n, Iface f, Entry<String, String> e) {
        return e.getKey();
    }

    public static void main(String[] args) {
        System.out.println(twice() + " " + types(null, null, java.util.Map.entry("k", "v")));
    }
}
