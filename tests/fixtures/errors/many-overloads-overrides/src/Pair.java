import java.util.List;
import java.util.Set;

interface Left {
    Object visit(int a);
    Object visit(long a);
    Object visit(String a);
    Object visit(Object a);
    Object visit(Integer a);
    Object visit(Number a);
    Object visit(String[] a);
    Object visit(int[] a);
    Object visit(List a);
    Object visit(List<String>[] a);
    Object visit(Set<Integer> a);
    Object visit(Outer<String>.Inner a);
    Object visit(Outer.Inner a, int b);
    Object visit(char a);
    Object visit(double a);
    Object visit(boolean a);
    Object visit(StringBuilder a);
    Object visit(Thread a);
    Object visit(Runnable a);
}

interface Right {
    Object visit(int a);
    Object visit(long a);
    Object visit(String a);
    Object visit(Object a);
    Object visit(Integer a);
    Object visit(Number a);
    Object visit(String[] a);
    Object visit(int[] a);
    Object visit(List a);
    Object visit(List<String>[] a);
    Object visit(Set<String> a);
    Object visit(Outer<String>.Inner a);
    Object visit(Outer.Inner a, int b);
    Object visit(char a);
    Object visit(double a);
    Object visit(boolean a);
    Object visit(StringBuilder a);
    Object visit(Thread a);
    Object visit(Runnable a);
}

interface Third {
    Object visit(int a);
    Object visit(long a);
    Object visit(String a);
    Object visit(Object a);
    Object visit(Integer a);
    Object visit(Number a);
    Object visit(String[] a);
    Object visit(int[] a);
    Object visit(List a);
    Object visit(List<String>[] a);
    Object visit(Set<Integer> a);
    Object visit(Outer<String>.Inner a);
    Object visit(Outer.Inner a, int b);
    Object visit(char a);
    Object visit(double a);
    Object visit(boolean a);
    Object visit(StringBuilder a);
    int visit(Thread a);
    Object visit(Runnable a);
}

interface Pair extends Left, Right {}

interface Other extends Left, Third {}
