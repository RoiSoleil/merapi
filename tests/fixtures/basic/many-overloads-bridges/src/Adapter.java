import java.util.List;
import java.util.Set;

abstract class Adapter<R, C> implements Visitor<R, C> {
    public R visit(int a) {
        return null;
    }
    public R visit(long a) {
        return null;
    }
    public R visit(String a) {
        return null;
    }
    public R visit(Object a) {
        return null;
    }
    public R visit(Integer a) {
        return null;
    }
    public R visit(Number a) {
        return null;
    }
    public R visit(String[] a) {
        return null;
    }
    public R visit(int[] a) {
        return null;
    }
    public R visit(List a) {
        return null;
    }
    public R visit(List<String>[] a) {
        return null;
    }
    public R visit(Set<Integer> a) {
        return null;
    }
    public R visit(Outer<String>.Inner a) {
        return null;
    }
    public R visit(Outer.Inner a, int b) {
        return null;
    }
    public R visit(char a) {
        return null;
    }
    public R visit(double a) {
        return null;
    }
    public R visit(boolean a) {
        return null;
    }
    public R visit(StringBuilder a) {
        return null;
    }
    public R visit(Thread a) {
        return null;
    }
    public R visit(Runnable a) {
        return null;
    }
    public R visit(Iterable<R> a) {
        return null;
    }
    public R visit(C c, String s) {
        return null;
    }
    public R visit(String s, C c) {
        return null;
    }
    public <S> R visit(List<S> a, S s) {
        return null;
    }
    public <S extends Number> R visit(S a, S s, C c) {
        return null;
    }
    void local(C c) {}
}
