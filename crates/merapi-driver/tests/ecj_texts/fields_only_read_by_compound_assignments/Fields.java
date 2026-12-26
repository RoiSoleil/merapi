import java.util.*; import java.util.function.*;
interface Tv { void t() throws Exception; }
class F0 { private String s = ""; void m() { s += "b"; } }
class F1 { private String s = ""; void m() { this.s += "b"; } }
class F2 { private String s = ""; Runnable r = () -> s += "b"; }
class F3 { private String s = ""; Runnable r = () -> { s += "b"; }; }
class F4 { private String s = ""; Runnable r = () -> { Runnable q = () -> s += "b"; q.run(); }; }
class F5 { private String s = ""; Supplier<Runnable> r = () -> () -> { s += "b"; }; }
class F6 { private String s = ""; void m(int k) { Object x = switch (k) { case 1 -> s += "b"; default -> null; }; x.hashCode(); } }
class F7 { private String s = ""; void m(int k) { switch (k) { case 1 -> s += "b"; default -> { } } } }
class F8 { private String s = ""; <U> void m(U u) { s += "b"; } }
class F9 { private String s = ""; void m() { class L { void q() { s += "b"; } } new L().q(); } }
class F10 { private String s = ""; void m() { new Object() { { s += "b"; } }; } }
class F11 { class I { private String s = ""; void m() { s += "b"; } } }
class F12 { static class I { private String s = ""; void m() { s += "b"; } } }
class F13 { class I<V> { private String s = ""; void m() { s += "b"; } } }
class F14 { private String s = ""; class I { void m() { s += "b"; } } }
class F15 { private String s = ""; static void m(F15 c) { c.s += "b"; } }
class F16 { private String s = ""; void m() { for (int i = 0; i < 2; s += "b", i++) { } } }
class F17 { private String s = ""; void m() { s += "b"; s += "b"; } Runnable r = () -> s += "b"; }
class F18 { private String s = ""; Tv r = () -> s += "b"; Supplier<Object> w = () -> s += "b"; }
class F19 { private static class P { String s = ""; } static class Q extends P { void m() { s += "b"; } } }
class F20 { private static class P<X> { String s = ""; } static class Q extends P<String> { void m() { s += "b"; super.s += "b"; } } }
class F21 { void m() { class L { private String s = ""; void q() { s += "b"; } } new L().q(); new Object() { private String s = ""; { s += "b"; } }; } static <Z> void n() { class L { private String s = ""; void q() { s += "b"; } } new L().q(); } }
class F22 { static void m() { class L { private String s = ""; void q() { s += "b"; } } new L().q(); new Object() { private String s = ""; { s += "b"; } }; } }
class F23 { enum N { A; private String s = ""; void m() { s += "b"; } } record R(int a) { private static String s = ""; void m() { s += "b"; } } }
class F24 { private String s = ""; class I { class K { private String s = ""; void m() { s += "b"; } } } F24 me; void z() { me.s += "b"; } }
class F25 { private static String s = ""; void m() { s += "b"; } }
class F26 { private static String s = ""; void m() { F26.s += "b"; } }
class F27 { private static String s = ""; Runnable r = () -> s += "b"; }
class F28 { private static String s = ""; Runnable r = () -> { s += "b"; }; }
class F29 { private static String s = ""; Runnable r = () -> { Runnable q = () -> s += "b"; q.run(); }; }
class F30 { private static String s = ""; Supplier<Runnable> r = () -> () -> { s += "b"; }; }
class F31 { private static String s = ""; void m(int k) { Object x = switch (k) { case 1 -> s += "b"; default -> null; }; x.hashCode(); } }
class F32 { private static String s = ""; void m(int k) { switch (k) { case 1 -> s += "b"; default -> { } } } }
class F33 { private static String s = ""; <U> void m(U u) { s += "b"; } }
class F34 { private static String s = ""; void m() { class L { void q() { s += "b"; } } new L().q(); } }
class F35 { private static String s = ""; void m() { new Object() { { s += "b"; } }; } }
class F36 { class I { private static String s = ""; void m() { s += "b"; } } }
class F37 { static class I { private static String s = ""; void m() { s += "b"; } } }
class F38 { class I<V> { private static String s = ""; void m() { s += "b"; } } }
class F39 { private static String s = ""; class I { void m() { s += "b"; } } }
class F40 { private static String s = ""; static void m(F40 c) { c.s += "b"; } }
class F41 { private static String s = ""; void m() { for (int i = 0; i < 2; s += "b", i++) { } } }
class F42 { private static String s = ""; void m() { s += "b"; s += "b"; } Runnable r = () -> s += "b"; }
class F43 { private static String s = ""; Tv r = () -> s += "b"; Supplier<Object> w = () -> s += "b"; }
class F44 { private static class P { static String s = ""; } static class Q extends P { void m() { s += "b"; } } }
class F45<T> { private String s = ""; void m() { s += "b"; } }
class F46<T> { private String s = ""; void m() { this.s += "b"; } }
class F47<T> { private String s = ""; Runnable r = () -> s += "b"; }
class F48<T> { private String s = ""; Runnable r = () -> { s += "b"; }; }
class F49<T> { private String s = ""; Runnable r = () -> { Runnable q = () -> s += "b"; q.run(); }; }
class F50<T> { private String s = ""; Supplier<Runnable> r = () -> () -> { s += "b"; }; }
class F51<T> { private String s = ""; void m(int k) { Object x = switch (k) { case 1 -> s += "b"; default -> null; }; x.hashCode(); } }
class F52<T> { private String s = ""; void m(int k) { switch (k) { case 1 -> s += "b"; default -> { } } } }
class F53<T> { private String s = ""; <U> void m(U u) { s += "b"; } }
class F54<T> { private String s = ""; void m() { class L { void q() { s += "b"; } } new L().q(); } }
class F55<T> { private String s = ""; void m() { new Object() { { s += "b"; } }; } }
class F56<T> { class I { private String s = ""; void m() { s += "b"; } } }
class F57<T> { static class I { private String s = ""; void m() { s += "b"; } } }
class F58<T> { class I<V> { private String s = ""; void m() { s += "b"; } } }
class F59<T> { private String s = ""; class I { void m() { s += "b"; } } }
class F60<T> { private String s = ""; static void m(F60<String> c) { c.s += "b"; } }
class F61<T> { private String s = ""; void m() { for (int i = 0; i < 2; s += "b", i++) { } } }
class F62<T> { private String s = ""; void m() { s += "b"; s += "b"; } Runnable r = () -> s += "b"; }
class F63<T> { private String s = ""; Tv r = () -> s += "b"; Supplier<Object> w = () -> s += "b"; }
class F64<T> { private static class P { String s = ""; } static class Q extends P { void m() { s += "b"; } } }
class F65<T> { private static class P<X> { String s = ""; } static class Q extends P<String> { void m() { s += "b"; super.s += "b"; } } }
class F66<T> { void m() { class L { private String s = ""; void q() { s += "b"; } } new L().q(); new Object() { private String s = ""; { s += "b"; } }; } static <Z> void n() { class L { private String s = ""; void q() { s += "b"; } } new L().q(); } }
class F67<T> { static void m() { class L { private String s = ""; void q() { s += "b"; } } new L().q(); new Object() { private String s = ""; { s += "b"; } }; } }
class F68<T> { enum N { A; private String s = ""; void m() { s += "b"; } } record R(int a) { private static String s = ""; void m() { s += "b"; } } }
class F69<T> { private String s = ""; class I { class K { private String s = ""; void m() { s += "b"; } } } F69<T> me; void z() { me.s += "b"; } }
class F70<T> { private static String s = ""; void m() { s += "b"; } }
class F71<T> { private static String s = ""; void m() { F71.s += "b"; } }
class F72<T> { private static String s = ""; Runnable r = () -> s += "b"; }
class F73<T> { private static String s = ""; Runnable r = () -> { s += "b"; }; }
class F74<T> { private static String s = ""; Runnable r = () -> { Runnable q = () -> s += "b"; q.run(); }; }
class F75<T> { private static String s = ""; Supplier<Runnable> r = () -> () -> { s += "b"; }; }
class F76<T> { private static String s = ""; void m(int k) { Object x = switch (k) { case 1 -> s += "b"; default -> null; }; x.hashCode(); } }
class F77<T> { private static String s = ""; void m(int k) { switch (k) { case 1 -> s += "b"; default -> { } } } }
class F78<T> { private static String s = ""; <U> void m(U u) { s += "b"; } }
class F79<T> { private static String s = ""; void m() { class L { void q() { s += "b"; } } new L().q(); } }
class F80<T> { private static String s = ""; void m() { new Object() { { s += "b"; } }; } }
class F81<T> { class I { private static String s = ""; void m() { s += "b"; } } }
class F82<T> { static class I { private static String s = ""; void m() { s += "b"; } } }
class F83<T> { class I<V> { private static String s = ""; void m() { s += "b"; } } }
class F84<T> { private static String s = ""; class I { void m() { s += "b"; } } }
class F85<T> { private static String s = ""; static void m(F85<String> c) { c.s += "b"; } }
class F86<T> { private static String s = ""; void m() { for (int i = 0; i < 2; s += "b", i++) { } } }
class F87<T> { private static String s = ""; void m() { s += "b"; s += "b"; } Runnable r = () -> s += "b"; }
class F88<T> { private static String s = ""; Tv r = () -> s += "b"; Supplier<Object> w = () -> s += "b"; }
class F89<T> { private static class P { static String s = ""; } static class Q extends P { void m() { s += "b"; } } }
class F90 { private int s = 0; void m() { s++; } }
class F91 { private int s = 0; void m() { this.s++; } }
class F92 { private int s = 0; Runnable r = () -> s++; }
