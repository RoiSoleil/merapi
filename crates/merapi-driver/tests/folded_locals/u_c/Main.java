package u_c;
import java.util.function.*; public class Main { static void p(Object o){ System.out.print(o + " "); } static void m(int x){ switch (x) { case 3: p("no"); break; case (true ? 5 : 6): p("yes"); } } public static void main(String[] a){ m(5); } }
