class Main { enum E { A, B } sealed interface I {} enum F implements I { X, Y }
 void a(E e) { switch (e) { case E x when x != null -> {} case A -> {} case A -> {} default -> {} } }
 void b(E e) { switch (e) { case E x -> {} case A -> {} case A -> {} } }
 void c(I e) { switch (e) { case F x -> {} case F.X -> {} case F.X -> {} } }
 void d(Object e) { switch (e) { case String s -> {} case "a" -> {} case "a" -> {} default -> {} } }
 void f(String e) { switch (e) { case String s -> {} case "a" -> {} case "a", "b", "b" -> {} } }
 void g(Integer e) { switch (e) { case Integer s -> {} case 1 -> {} case 1 -> {} } }
 void h(I e) { switch (e) { case F.X -> {} case F.X -> {} } }
 void i(I e) { switch (e) { case F.X -> {} case F.X -> {} case F f when f != null -> {} } }
}
