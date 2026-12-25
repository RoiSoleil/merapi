module m.n {
	requires org.absent; requires transitive static also.absent;
	exports p.q; opens p.r.s to x.y;
	uses p.q.Service; uses other.z.Service;
	provides p.q.Service with p.q.impl.Impl; provides java.lang.Runnable with p.q.Run, z.Zed;
}
