package pool.branchtypes;

import java.util.*;
class Cond {
    List<String> a(List<String> l) {
        return l instanceof ArrayList ? (ArrayList<String>) l : new ArrayList<>(l);
    }
    Object b(boolean c, String s) {
        return c ? "a" : s;
    }
    String c(boolean c, String s) {
        return String.format("%s", c ? "a" : s);
    }
    Number d(boolean c, Integer i, Long l) {
        return c ? i : l;
    }
    Object e(boolean c, int[] i, String[] l) {
        return c ? i : l;
    }
    Object f(boolean c, String s) {
        return c ? null : s;
    }
    Runnable g(boolean c, Thread s) {
        return c ? () -> {} : s;
    }
    List<String> h(boolean c, ArrayList<String> x, LinkedList<String> y) {
        return c ? x : y;
    }
    Object i(int k, Object o) {
        return switch (k) { case 1 -> "a"; case 2 -> new StringBuilder(); default -> o; };
    }
    CharSequence j(int k) {
        return switch (k) { case 1 -> "a"; case 2 -> "b"; default -> "c"; };
    }
}
