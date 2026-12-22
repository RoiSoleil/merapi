import java.util.List;
import java.util.Set;

public abstract class Base<T> {
    public Object visit(int a) {
        return null;
    }
    public Object visit(long a) {
        return null;
    }
    public Object visit(String a) {
        return null;
    }
    public Object visit(Object a) {
        return null;
    }
    public Object visit(Integer a) {
        return null;
    }
    public Object visit(Number a) {
        return null;
    }
    public Object visit(String[] a) {
        return null;
    }
    public Object visit(int[] a) {
        return null;
    }
    public Object visit(List a) {
        return null;
    }
    public Object visit(List<String>[] a) {
        return null;
    }
    public Object visit(Set<Integer> a) {
        return null;
    }
    public Object visit(Outer<String>.Inner a) {
        return null;
    }
    public Object visit(Outer.Inner a, int b) {
        return null;
    }
    public Object visit(char a) {
        return null;
    }
    public Object visit(double a) {
        return null;
    }
    public Object visit(boolean a) {
        return null;
    }
    public Object visit(StringBuilder a) {
        return null;
    }
    public Object visit(Thread a) {
        return null;
    }
    public Object visit(Runnable a) {
        return null;
    }
    public final Object visit(T a, int b) {
        return null;
    }
    public static Object visit(String a, long b) {
        return null;
    }
    protected Object visit(List<T> a, T b) throws java.io.IOException {
        return null;
    }
    public Object visit(Set<T> a, T[] b) {
        return null;
    }
}
