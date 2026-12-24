package u_b;
import java.util.function.*; public class Main { static void p(Object o){ System.out.print(o + " "); } static void m(int x){ final int k = true ? 3 : x; Supplier<Integer> q = () -> k; p(q.get()); } public static void main(String[] a){ m(5); } }
