package u_d;
import java.util.function.*; public class Main { static void p(Object o){ System.out.print(o + " "); } static void m(int x){ final int k = true ? 3 : x; p(k); p("" + k); int z = k + 1; p(z); } public static void main(String[] a){ m(5); } }
