class A<V> {
	public class Nested {
		public class In<U> {
			public class Inner<W> {}
		}
		public <X> void create() {
			new In.Inner<X>();
		}
	}
}
