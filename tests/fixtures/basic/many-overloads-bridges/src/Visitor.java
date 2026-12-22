import java.util.List;
import java.util.Set;

public interface Visitor<R, C> {
    R visit(int a);
    R visit(long a);
    R visit(String a);
    R visit(Object a);
    R visit(Integer a);
    R visit(Number a);
    R visit(String[] a);
    R visit(int[] a);
    R visit(List a);
    R visit(List<String>[] a);
    R visit(Set<Integer> a);
    R visit(Outer<String>.Inner a);
    R visit(Outer.Inner a, int b);
    R visit(char a);
    R visit(double a);
    R visit(boolean a);
    R visit(StringBuilder a);
    R visit(Thread a);
    R visit(Runnable a);
    R visit(Iterable<R> a);
    R visit(C c, String s);
    R visit(String s, C c);
    <S> R visit(List<S> a, S s);
    <S extends Number> R visit(S a, S s, C c);
    default Object visit(C c, int x, int y) {
        return null;
    }
}
