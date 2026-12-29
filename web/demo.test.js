'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { createDemo, judgeScenario } = require('./demo.js');

const base = () =>
  createDemo({
    milestones: [
      { title: 'Design mockups', amount: 30 },
      { title: 'Final delivery', amount: 70 },
    ],
    deadlineDays: 14,
    startBalance: 1000,
    now: 1700000000000,
  });

test('full lifecycle: deposit, release all, balances settle', () => {
  const d = base();
  d.deposit();
  assert.deepEqual(d.state.balances, { client: 900, contract: 100, freelancer: 0 });
  assert.equal(d.locked(), 100);
  assert.throws(() => d.release(0), /DeliveryNotSubmitted/);
  d.submitDelivery(0, 'sha256:mockups-v1');
  d.release(0);
  assert.equal(d.locked(), 70);
  d.submitNextDelivery();
  d.releaseNext();
  assert.deepEqual(d.state.balances, { client: 900, contract: 0, freelancer: 100 });
  assert.equal(d.state.phase, 'closed');
});

test('refund only after deadline, returns unreleased remainder', () => {
  const d = base();
  d.deposit();
  d.submitDelivery(0, 'sha256:a');
  d.release(0);
  assert.throws(() => d.refund(), /DeadlineNotReached/);
  d.advancePastDeadline();
  assert.equal(d.refund(), 70);
  assert.deepEqual(d.state.balances, { client: 970, contract: 0, freelancer: 30 });
  assert.throws(() => d.refund(), /AlreadyRefunded/);
  assert.throws(() => d.release(1), /NotFunded/);
});

test('mutual cancel returns remainder immediately, closes escrow', () => {
  const d = base();
  d.deposit();
  d.submitDelivery(0, 'sha256:a');
  d.release(0);
  assert.equal(d.cancel(), 70);
  assert.equal(d.state.cancelled, true);
  assert.equal(d.locked(), 0);
  assert.throws(() => d.deposit(), /AlreadyRefunded/);
  assert.throws(() => d.cancel(), /AlreadyRefunded/);
});

test('guards mirror contract errors', () => {
  assert.throws(() => createDemo({ milestones: [] }), /InvalidMilestones/);
  assert.throws(
    () => createDemo({ milestones: [{ title: 'X', amount: 0 }] }),
    /InvalidMilestones/
  );
  assert.throws(
    () => createDemo({ milestones: [{ title: 'X', amount: 1 }], deadlineDays: 0 }),
    /InvalidDeadline/
  );
  const d = base();
  assert.throws(() => d.release(0), /NotFunded/);
  assert.throws(() => d.refund(), /NotFunded/);
  d.deposit();
  assert.throws(() => d.deposit(), /AlreadyFunded/);
  assert.throws(() => d.release(9), /MilestoneIndexOutOfRange/);
  assert.throws(() => d.submitDelivery(0, ''), /InvalidDeliveryHash/);
  d.submitDelivery(0, 'sha256:a');
  assert.throws(() => d.submitDelivery(0, 'sha256:b'), /AlreadyDelivered/);
  d.release(0);
  assert.throws(() => d.release(0), /MilestoneAlreadyReleased/);
});

test('extend deadline moves the refund window (mirrors extend_deadline)', () => {
  const d = base();
  d.deposit();
  assert.throws(() => d.extendDeadline(0), /InvalidDeadline/);
  assert.throws(() => d.extendDeadline(-3), /InvalidDeadline/);
  const before = d.state.deadline;
  d.extendDeadline(7);
  assert.equal(d.state.deadline, before + 7 * 86400000);
  // Refund still blocked before the (extended) deadline; release still works.
  assert.throws(() => d.refund(), /DeadlineNotReached/);
  d.submitDelivery(0, 'sha256:a');
  d.release(0);
  d.advancePastDeadline();
  assert.equal(d.refund(), 70);
  // Closed escrow cannot be extended/reopened.
  assert.throws(() => d.extendDeadline(7), /AlreadyRefunded/);
});

test('anti-ghosting claim after review window; refund reserves claimable', () => {
  const d = base(); // reviewDays default 7, deadline 14d
  d.deposit();
  assert.throws(() => d.claim(0), /DeliveryNotSubmitted/);
  d.submitDelivery(0, 'sha256:a');
  assert.throws(() => d.claim(0), /ReviewWindowNotElapsed/);
  d.advancePastReview();
  assert.equal(d.claim(0), 30);
  assert.deepEqual(d.state.balances, { client: 900, contract: 70, freelancer: 30 });
  assert.throws(() => d.claim(0), /MilestoneAlreadyReleased/);
  // Refund cannot claw back a delivered, review-elapsed milestone.
  const e = base();
  e.deposit();
  e.submitDelivery(0, 'sha256:a');
  e.advancePastReview();
  e.advancePastDeadline();
  assert.equal(e.refund(), 70);
  assert.equal(e.locked(), 30);
  assert.equal(e.claim(0), 30);
  assert.deepEqual(e.state.balances, { client: 970, contract: 0, freelancer: 30 });
  assert.throws(
    () => createDemo({ milestones: [{ title: 'X', amount: 1 }], reviewDays: 0 }),
    /InvalidReviewWindow/
  );
});

test('judge scenario: full anti-ghosting story in one click', () => {
  const r = judgeScenario();
  assert.equal(r.steps.length, 6);
  assert.ok(r.steps.every((s) => s.ok), JSON.stringify(r.steps));
  assert.equal(r.steps[1].error, 'DeliveryNotSubmitted');
  assert.equal(r.steps[3].error, 'ReviewWindowNotElapsed');
  assert.deepEqual(r.balances, { client: 900, contract: 0, freelancer: 100 });
  assert.equal(r.locked, 0);
});
